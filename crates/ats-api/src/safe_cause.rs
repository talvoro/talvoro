//! The loggable form of an error cause, without PII or secrets (spec §5.3, REL-08).
//!
//! A driver or client error message can echo request data: PostgreSQL repeats the offending
//! value (`Key (email)=(ana@example.com) already exists`), and HTTP client errors print URLs with
//! their query strings. [`SafeCause`] therefore never formats a foreign error. It keeps:
//!
//! - the `Display` of our own error types, whose messages are fixed and carry no request data;
//! - for `sqlx` errors, value-free fields only: the variant, the SQLSTATE code, the error kind,
//!   the constraint and table names, and the I/O error kind;
//! - `<redacted>` for any other foreign error, which ends the chain.

use std::error::Error;
use std::fmt::Write as _;

use ats_core::ai::LlmError;
use ats_core::db::DbError;

use crate::error::{ApiError, BareStatus, HandlerPanicked};

/// What may be logged about an error and its `source()` chain.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SafeCause {
    /// Our own messages, joined with `: `, ending with the class of the first foreign error.
    pub summary: String,
    /// The `sqlx::Error` variant, for example `database` or `pool_timed_out`.
    pub db_error: Option<&'static str>,
    /// For a database error: `unique_violation`, `foreign_key_violation`, `not_null_violation`,
    /// `check_violation`, or `other`.
    pub db_error_kind: Option<&'static str>,
    /// For a database error: the SQLSTATE code, for example `23505`.
    pub sqlstate: Option<String>,
    /// For a database error: the violated constraint, when the server names one.
    pub constraint: Option<String>,
    /// For a database error: the table, when the server names one.
    pub table: Option<String>,
    /// For an I/O error: its `std::io::ErrorKind`, for example `ConnectionRefused`.
    pub io_kind: Option<String>,
}

impl SafeCause {
    pub fn of(error: &(dyn Error + 'static)) -> Self {
        let mut cause = Self::default();
        let mut next = Some(error);
        while let Some(err) = next {
            if !cause.summary.is_empty() {
                cause.summary.push_str(": ");
            }
            if is_own(err) {
                let _ = write!(cause.summary, "{err}");
                next = err.source();
            } else if let Some(sqlx_err) = err.downcast_ref::<sqlx::Error>() {
                cause.record_sqlx(sqlx_err);
                break;
            } else if let Some(io_err) = err.downcast_ref::<std::io::Error>() {
                cause.summary.push_str("i/o error");
                cause.io_kind = Some(format!("{:?}", io_err.kind()));
                break;
            } else {
                cause.summary.push_str("<redacted>");
                break;
            }
        }
        cause
    }

    fn record_sqlx(&mut self, err: &sqlx::Error) {
        let variant = sqlx_variant(err);
        self.db_error = Some(variant);
        self.summary.push_str(&variant.replace('_', " "));
        self.summary.push_str(" error");
        match err {
            sqlx::Error::Database(db) => {
                self.db_error_kind = Some(match db.kind() {
                    sqlx::error::ErrorKind::UniqueViolation => "unique_violation",
                    sqlx::error::ErrorKind::ForeignKeyViolation => "foreign_key_violation",
                    sqlx::error::ErrorKind::NotNullViolation => "not_null_violation",
                    sqlx::error::ErrorKind::CheckViolation => "check_violation",
                    _ => "other",
                });
                self.sqlstate = db.code().map(|code| code.into_owned());
                self.constraint = db.constraint().map(str::to_owned);
                self.table = db.table().map(str::to_owned);
            }
            sqlx::Error::Io(io_err) => self.io_kind = Some(format!("{:?}", io_err.kind())),
            _ => {}
        }
    }
}

/// Our error types. Their messages are fixed text plus numbers, never request data.
fn is_own(err: &(dyn Error + 'static)) -> bool {
    err.is::<ApiError>()
        || err.is::<DbError>()
        || err.is::<LlmError>()
        || err.is::<BareStatus>()
        || err.is::<HandlerPanicked>()
}

fn sqlx_variant(err: &sqlx::Error) -> &'static str {
    match err {
        sqlx::Error::Configuration(_) => "configuration",
        sqlx::Error::InvalidArgument(_) => "invalid_argument",
        sqlx::Error::Database(_) => "database",
        sqlx::Error::Io(_) => "io",
        sqlx::Error::Tls(_) => "tls",
        sqlx::Error::Protocol(_) => "protocol",
        sqlx::Error::RowNotFound => "row_not_found",
        sqlx::Error::TypeNotFound { .. } => "type_not_found",
        sqlx::Error::ColumnIndexOutOfBounds { .. } => "column_index_out_of_bounds",
        sqlx::Error::ColumnNotFound(_) => "column_not_found",
        sqlx::Error::ColumnDecode { .. } => "column_decode",
        sqlx::Error::Encode(_) => "encode",
        sqlx::Error::Decode(_) => "decode",
        sqlx::Error::AnyDriverError(_) => "driver",
        sqlx::Error::PoolTimedOut => "pool_timed_out",
        sqlx::Error::PoolClosed => "pool_closed",
        sqlx::Error::WorkerCrashed => "worker_crashed",
        sqlx::Error::Migrate(_) => "migrate",
        sqlx::Error::InvalidSavePointStatement => "invalid_savepoint_statement",
        sqlx::Error::BeginFailed => "begin_failed",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLANTED: &str = "host db.internal user admin value ana@example.com";

    #[test]
    fn a_foreign_cause_is_redacted() {
        let cause = SafeCause::of(&ApiError::internal(PLANTED));
        assert_eq!(cause.summary, "internal error: <redacted>");
        assert_eq!(cause.db_error, None);
    }

    #[test]
    fn our_messages_are_kept_and_sqlx_text_is_dropped() {
        let err = ApiError::from(DbError::from(sqlx::Error::Protocol(PLANTED.into())));
        let cause = SafeCause::of(&err);
        assert_eq!(
            cause.summary,
            "internal error: a database operation failed: protocol error"
        );
        assert_eq!(cause.db_error, Some("protocol"));
    }

    #[test]
    fn llm_gateway_messages_are_kept() {
        let err = ApiError::from(LlmError::Storage(DbError::from(sqlx::Error::Protocol(
            PLANTED.into(),
        ))));
        let cause = SafeCause::of(&err);
        assert_eq!(
            cause.summary,
            "internal error: the LLM usage store failed: a database operation failed: protocol error"
        );
        let cause = SafeCause::of(&ApiError::from(LlmError::Timeout));
        assert_eq!(
            cause.summary,
            "upstream failed: the LLM provider did not answer in time"
        );
    }

    #[test]
    fn an_io_error_keeps_only_its_kind() {
        let io = std::io::Error::new(std::io::ErrorKind::ConnectionRefused, PLANTED);
        let err = ApiError::from(DbError::Unavailable(sqlx::Error::Io(io)));
        let cause = SafeCause::of(&err);
        assert_eq!(
            cause.summary,
            "service unavailable: the database is unavailable: io error"
        );
        assert_eq!(cause.db_error, Some("io"));
        assert_eq!(cause.io_kind.as_deref(), Some("ConnectionRefused"));
    }

    #[test]
    fn a_pool_timeout_is_named() {
        let err = ApiError::from(DbError::Unavailable(sqlx::Error::PoolTimedOut));
        assert_eq!(SafeCause::of(&err).db_error, Some("pool_timed_out"));
    }

    #[test]
    fn a_bare_io_error_keeps_only_its_kind() {
        let io = std::io::Error::other(PLANTED);
        let cause = SafeCause::of(&ApiError::upstream_failed(io));
        assert_eq!(cause.summary, "upstream failed: i/o error");
        assert_eq!(cause.io_kind.as_deref(), Some("Other"));
    }

    proptest::proptest! {
        #[test]
        fn no_foreign_text_ever_reaches_the_summary(text in "[a-z@. ]{1,40}") {
            let planted = format!("zz{text}zz");
            for err in [
                ApiError::internal(planted.clone()),
                ApiError::upstream_failed(std::io::Error::other(planted.clone())),
                ApiError::from(DbError::from(sqlx::Error::Protocol(planted.clone()))),
                ApiError::from(DbError::from(sqlx::Error::ColumnNotFound(planted.clone()))),
                ApiError::from(DbError::Query(Box::new(std::io::Error::other(planted.clone())))),
            ] {
                let cause = SafeCause::of(&err);
                proptest::prop_assert!(!cause.summary.contains(&planted), "{:?}", cause);
                proptest::prop_assert!(!format!("{cause:?}").contains(&planted), "{:?}", cause);
            }
        }
    }
}
