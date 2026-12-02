//! The consent ledger and the compliance audit trail (consent and privacy spec §4, §5.3, §5.5,
//! §7.7; ADR 0004 §1, §3).
//!
//! - [`consents`]: the closed values of a consent ledger row and the rule that turns a pair's
//!   latest row into its state (active, withdrawn, expired, or none).
//! - [`audit`]: the actions, actors, subjects, and typed details of the compliance audit trail.
//! - [`append_only`]: the append-only tables and the startup check of the API role's privileges.
//!
//! Neither table holds personal data: rows carry IDs, closed-set values, timestamps, hashes, and
//! values Talvoro generates (a Message-ID, a request ID). The repository functions that read and
//! write them are [`crate::repo::privacy_consents`] and [`crate::repo::audit_logs`].

pub mod append_only;
pub mod audit;
pub mod consents;
