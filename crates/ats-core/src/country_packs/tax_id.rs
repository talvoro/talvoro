//! Tax IDs: their kinds, the validated value, and the validation errors (spec §8).
//!
//! Nothing here is specific to a country. Each pack defines its own kinds (for example
//! `TaxIdKind::CPF` in `br/`) and builds [`TaxId`] values after validating them.

use std::fmt;

use super::CountryCode;

/// Whether a kind of tax ID identifies an organization or a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaxIdSubject {
    Organization,
    /// A person's tax ID is PII: [`TaxId`] never shows it in `Debug` or `Display`.
    Person,
}

/// A kind of tax ID, such as EIN, VAT number, or CPF. The packs define the kinds as associated
/// constants in their own directories.
#[derive(Clone, Copy)]
pub struct TaxIdKind {
    id: &'static str,
    label: &'static str,
    subject: TaxIdSubject,
}

impl TaxIdKind {
    pub(super) const fn new(id: &'static str, label: &'static str, subject: TaxIdSubject) -> Self {
        Self { id, label, subject }
    }

    /// The stable ID used in the API, such as `ein` or `vat`.
    pub fn as_str(self) -> &'static str {
        self.id
    }

    /// The `en-US` label, such as `EIN` or `VAT number`.
    pub fn label(self) -> &'static str {
        self.label
    }

    pub fn subject(self) -> TaxIdSubject {
        self.subject
    }
}

/// Kinds are equal when their IDs are; a test keeps the IDs unique across packs.
impl PartialEq for TaxIdKind {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for TaxIdKind {}

impl std::hash::Hash for TaxIdKind {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl fmt::Debug for TaxIdKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label)
    }
}

/// Why a tax ID was rejected. No variant carries the input, so an error never echoes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum TaxIdError {
    #[error("this kind of tax ID is not used in this country")]
    UnsupportedKind,
    #[error("the tax ID does not have the expected format")]
    InvalidFormat,
    #[error("the tax ID check digits do not match")]
    InvalidChecksum,
    #[error("the tax ID is not a value that is assigned")]
    InvalidValue,
}

impl TaxIdError {
    /// The stable code of a `validation-failed` error item (spec §4).
    pub fn code(self) -> &'static str {
        match self {
            Self::UnsupportedKind => "tax_id.unsupported_kind",
            Self::InvalidFormat => "tax_id.invalid_format",
            Self::InvalidChecksum => "tax_id.invalid_checksum",
            Self::InvalidValue => "tax_id.invalid_value",
        }
    }
}

/// Removes spaces, dots, dashes, and slashes, and uppercases ASCII letters. Packs then check the
/// result character by character, so any other character fails their format check.
pub fn normalize_tax_id(input: &str) -> String {
    input
        .chars()
        .filter(|c| !matches!(c, ' ' | '.' | '-' | '/'))
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// A validated tax ID.
///
/// For a person's kind (SSN, CPF), `Debug` and `Display` show the kind and the country only:
/// the value is PII (REL-08). Read it explicitly with [`TaxId::normalized`] or
/// [`TaxId::formatted`].
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct TaxId {
    kind: TaxIdKind,
    country: CountryCode,
    normalized: String,
    formatted: String,
}

impl TaxId {
    /// Only the packs build tax IDs, after validating them.
    pub(super) fn new(
        kind: TaxIdKind,
        country: CountryCode,
        normalized: String,
        formatted: String,
    ) -> Self {
        Self {
            kind,
            country,
            normalized,
            formatted,
        }
    }

    pub fn kind(&self) -> TaxIdKind {
        self.kind
    }

    pub fn country(&self) -> CountryCode {
        self.country
    }

    /// The value without separators, uppercase, such as `DE136695976`.
    pub fn normalized(&self) -> &str {
        &self.normalized
    }

    /// The national display form, such as `12.345.678/0001-95`.
    pub fn formatted(&self) -> &str {
        &self.formatted
    }

    fn is_redacted(&self) -> bool {
        self.kind.subject() == TaxIdSubject::Person
    }
}

const REDACTED: &str = "[redacted]";

impl fmt::Debug for TaxId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (normalized, formatted) = if self.is_redacted() {
            (REDACTED, REDACTED)
        } else {
            (self.normalized.as_str(), self.formatted.as_str())
        };
        f.debug_struct("TaxId")
            .field("kind", &self.kind)
            .field("country", &self.country)
            .field("normalized", &normalized)
            .field("formatted", &formatted)
            .finish()
    }
}

impl fmt::Display for TaxId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_redacted() {
            write!(f, "{} {REDACTED}", self.kind.label())
        } else {
            f.write_str(&self.formatted)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizing_removes_separators_and_uppercases() {
        assert_eq!(normalize_tax_id(" 12.abc/345-01 "), "12ABC34501");
        assert_eq!(normalize_tax_id("\u{e9}_x"), "\u{e9}_X");
    }

    #[test]
    fn errors_have_stable_codes() {
        assert_eq!(
            TaxIdError::InvalidChecksum.code(),
            "tax_id.invalid_checksum"
        );
        assert_eq!(TaxIdError::InvalidFormat.code(), "tax_id.invalid_format");
        assert_eq!(TaxIdError::InvalidValue.code(), "tax_id.invalid_value");
        assert_eq!(
            TaxIdError::UnsupportedKind.code(),
            "tax_id.unsupported_kind"
        );
    }
}
