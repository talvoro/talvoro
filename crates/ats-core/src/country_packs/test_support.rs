//! Helpers shared by the packs' checksum tests (AC 2 and AC 4).

use proptest::prelude::*;

use super::{TaxId, TaxIdError};

/// The characters a mutation writes. Separators are left out: normalization removes them, so
/// they would not change the value. Lowercase letters are left out for the same reason.
pub const MUTATION_ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ_";

/// A change of one character, or a swap of two adjacent characters, of a value.
#[derive(Debug, Clone)]
pub enum Mutation {
    Replace { at: usize, with: u8 },
    Swap { at: usize },
}

impl Mutation {
    /// Applies the mutation to `value`, or `None` when it would leave `value` unchanged.
    pub fn apply(&self, value: &str) -> Option<String> {
        let mut bytes = value.as_bytes().to_vec();
        match *self {
            Self::Replace { at, with } => {
                let at = at % bytes.len();
                if bytes[at] == with {
                    return None;
                }
                bytes[at] = with;
            }
            Self::Swap { at } => {
                let at = at % (bytes.len() - 1);
                if bytes[at] == bytes[at + 1] {
                    return None;
                }
                bytes.swap(at, at + 1);
            }
        }
        Some(String::from_utf8(bytes).expect("ASCII"))
    }
}

pub fn mutation() -> impl Strategy<Value = Mutation> {
    prop_oneof![
        (any::<usize>(), prop::sample::select(MUTATION_ALPHABET))
            .prop_map(|(at, with)| Mutation::Replace { at, with }),
        any::<usize>().prop_map(|at| Mutation::Swap { at }),
    ]
}

/// AC 2 for one mutated value. The value must fail with `InvalidChecksum` or `InvalidFormat`,
/// unless the test's own reference implementation of the published algorithm accepts it too:
/// then the change is a collision the algorithm cannot detect (for example CPF `704.999.622-06`
/// and `804.999.622-06`): the validator must then accept it as well, or reject it only as a value
/// that is never assigned (an all-identical CPF or CNPJ).
pub fn assert_mutation_rejected(
    mutated: &str,
    result: &Result<TaxId, TaxIdError>,
    reference_accepts: bool,
) -> Result<(), TestCaseError> {
    if reference_accepts {
        prop_assert!(
            matches!(result, Ok(_) | Err(TaxIdError::InvalidValue)),
            "{mutated}: the reference accepts it, the validator returns {result:?}"
        );
    } else {
        prop_assert!(
            matches!(
                result,
                Err(TaxIdError::InvalidChecksum | TaxIdError::InvalidFormat)
            ),
            "{mutated}: expected InvalidChecksum or InvalidFormat, got {result:?}"
        );
    }
    Ok(())
}

/// A committed test vector: its first columns and the value.
pub struct Vector {
    pub columns: Vec<&'static str>,
    pub value: &'static str,
}

/// The rows of a tab-separated vector file; the value is the last column.
pub fn vectors(file: &'static str) -> Vec<Vector> {
    file.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut columns: Vec<&str> = line.split('\t').collect();
            let value = columns.pop().expect("a value");
            Vector { columns, value }
        })
        .collect()
}
