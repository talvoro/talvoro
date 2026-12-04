//! Helpers shared by the packs' tests: the checksum tests (AC 2 and AC 4) and the guardrail's
//! modified rule sets (job requisitions spec S2, AC 7).

use std::cell::Cell;

use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};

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

/// Every mutation of `value`: each character replaced by each other character of
/// [`MUTATION_ALPHABET`], and each swap of two different adjacent characters.
pub fn every_mutation(value: &str) -> impl Iterator<Item = String> + '_ {
    let len = value.len();
    let replacements = (0..len).flat_map(|at| {
        MUTATION_ALPHABET
            .iter()
            .map(move |&with| Mutation::Replace { at, with })
    });
    let swaps = (0..len.saturating_sub(1)).map(|at| Mutation::Swap { at });
    replacements
        .chain(swaps)
        .filter_map(move |mutation| mutation.apply(value))
}

/// The largest share of a checksum kind's mutations that the reference may accept. The published
/// algorithms miss only a few changes (see the named collision tests); a larger share means the
/// reference, the generator, or the mutations are wrong, and the property would prove little.
pub const MAX_EXEMPTED_SHARE: f64 = 0.05;

/// The bound for the CNPJ. Its published check digits give each character its ASCII code minus
/// 48, so every digit has letter twins in the same class modulo 11 (`1` and `G`, `0` and `F`
/// and `Q`), and no check digit can tell them apart. That alone is about 4.6 % of all mutations.
pub const MAX_EXEMPTED_SHARE_CNPJ: f64 = 0.07;

/// The number of valid values whose every mutation is checked, per checksum kind.
const VALUES_PER_KIND: u32 = 256;

/// AC 2 for one checksum kind: for each of [`VALUES_PER_KIND`] values that `valid` builds, every
/// mutation fails as [`assert_mutation_rejected`] requires. Then the mutations the reference
/// accepts (the exemptions) must stay under `max_exempted_share` of all mutations.
pub fn check_every_mutation<S, V, R>(
    kind: &str,
    max_exempted_share: f64,
    valid: S,
    validate: V,
    reference_accepts: R,
) where
    S: Strategy<Value = String>,
    V: Fn(&str) -> Result<TaxId, TaxIdError>,
    R: Fn(&str) -> bool,
{
    let checked = Cell::new(0u64);
    let exempted = Cell::new(0u64);
    let mut runner = TestRunner::new(Config {
        cases: VALUES_PER_KIND,
        failure_persistence: None,
        ..Config::default()
    });
    let outcome = runner.run(&valid, |value| {
        for mutated in every_mutation(&value) {
            let accepted = reference_accepts(&mutated);
            checked.set(checked.get() + 1);
            if accepted {
                exempted.set(exempted.get() + 1);
            }
            assert_mutation_rejected(&mutated, &validate(&mutated), accepted)?;
        }
        Ok(())
    });
    if let Err(failure) = outcome {
        panic!("{kind}: {failure}");
    }
    let (checked, exempted) = (checked.get(), exempted.get());
    assert!(checked > 0, "{kind}: no mutation was checked");
    let share = exempted as f64 / checked as f64;
    println!(
        "{kind}: {exempted} of {checked} mutations exempted ({:.2} %)",
        share * 100.0
    );
    assert!(
        share < max_exempted_share,
        "{kind}: the reference accepts {exempted} of {checked} mutations ({:.2} %)",
        share * 100.0
    );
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

/// Every pack's guardrail files, in the registry's order: the input of `rules_version`.
pub fn job_rule_files() -> Vec<super::JobRuleFiles> {
    super::CountryPackRegistry::packs()
        .iter()
        .map(|pack| *pack.job_rule_files())
        .collect()
}

/// Which file of a pack a modification changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobRuleFileKind {
    Rules,
    Phrases,
    Vectors,
    Data,
}

/// `files` with the first file of `kind` of the pack at `pack_index` changed by `change`. The
/// changed text is leaked, so it is `'static` like a committed file.
pub fn modified_job_rule_files(
    files: &[super::JobRuleFiles],
    pack_index: usize,
    kind: JobRuleFileKind,
    change: impl Fn(&str) -> String,
) -> Vec<super::JobRuleFiles> {
    use super::job_rules::RuleFile;

    let leak = |file: RuleFile| RuleFile {
        name: file.name,
        text: Box::leak(change(file.text).into_boxed_str()),
    };
    let leak_language = |list: &'static [(crate::jobs::JobLanguage, RuleFile)]| {
        let mut list = list.to_vec();
        list[0].1 = leak(list[0].1);
        &*Box::leak(list.into_boxed_slice())
    };
    let mut files = files.to_vec();
    let pack = &mut files[pack_index];
    match kind {
        JobRuleFileKind::Rules => pack.rules = leak(pack.rules),
        JobRuleFileKind::Phrases => pack.phrases = leak_language(pack.phrases),
        JobRuleFileKind::Vectors => pack.vectors = leak_language(pack.vectors),
        JobRuleFileKind::Data => {
            let mut data = pack.data.to_vec();
            data[0] = leak(data[0]);
            pack.data = Box::leak(data.into_boxed_slice());
        }
    }
    files
}
