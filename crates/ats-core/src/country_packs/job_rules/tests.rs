//! The guardrail's rule files (job requisitions spec §6.2, §6.3, S2 AC 1, 2, 4 and 7; ADR 0005
//! §4).

use super::*;
use crate::country_packs::test_support::{
    JobRuleFileKind, job_rule_files, modified_job_rule_files,
};
use crate::country_packs::{CountryCode, CountryPackRegistry};

fn file(name: &'static str, text: &'static str) -> RuleFile {
    RuleFile { name, text }
}

const RULES: &str = "# header\nx.sex.only\tblock\tsex_or_gender\tA law\n";

fn files(rules: &'static str, phrases: &'static str) -> JobRuleFiles {
    JobRuleFiles {
        rules: file("job_rules.tsv", rules),
        phrases: Box::leak(Box::new([(
            JobLanguage::EnUs,
            file("job_phrases.en-US.tsv", phrases),
        )])),
        vectors: &[],
        data: &[],
    }
}

/// AC 2: every pack's files parse: no malformed line, no duplicate rule, no unknown severity or
/// category, no phrase of an unknown rule, no phrase without a word. Each pack has rules, and
/// phrases in `en-US` and `pt-BR`; every rule ID starts with the pack's ID.
#[test]
fn every_pack_parses_with_phrases_in_both_languages() {
    for pack in CountryPackRegistry::packs() {
        let rules = pack.job_rules();
        assert_eq!(rules.pack, pack.id());
        assert!(!rules.rules.is_empty(), "{}", pack.id());
        for rule in &rules.rules {
            assert!(
                rule.id.starts_with(&format!("{}.", pack.id())),
                "{}: {}",
                pack.id(),
                rule.id
            );
        }
        for &language in JobLanguage::ALL {
            assert!(
                !rules.phrases(language).is_empty(),
                "{}: no phrases in {language}",
                pack.id()
            );
        }
    }
}

/// AC 4: a pack has vectors for exactly the languages it has phrases for, and they name only
/// rules of the pack or the baseline. A pack without vectors for a language it has phrases for
/// fails here.
#[test]
fn every_pack_has_vectors_for_exactly_its_phrase_languages() {
    let baseline = CountryPackRegistry::baseline_job_rules();
    for pack in CountryPackRegistry::packs() {
        let files = pack.job_rule_files();
        assert_eq!(
            vector_coverage(files),
            Ok(()),
            "{}: phrases and vectors differ",
            pack.id()
        );
        for &language in JobLanguage::ALL {
            let vectors = vectors(files, language, pack.job_rules(), baseline);
            assert!(
                vectors.iter().any(|v| v.expected.is_some())
                    && vectors.iter().any(|v| v.expected.is_none()),
                "{}: {language} needs texts that must flag and texts that must not",
                pack.id()
            );
        }
    }
}

/// The check of [`every_pack_has_vectors_for_exactly_its_phrase_languages`] fails for a pack
/// with phrases but no vectors in a language.
#[test]
fn a_language_with_phrases_but_no_vectors_fails_the_coverage_check() {
    let files = files(RULES, "# header\nx.sex.only\tmen only\n");
    assert_eq!(
        vector_coverage(&files),
        Err(vec![JobLanguage::EnUs]),
        "phrases in en-US, no vectors"
    );
}

/// The languages whose phrase and vector files do not both exist, or `Ok`.
fn vector_coverage(files: &JobRuleFiles) -> Result<(), Vec<JobLanguage>> {
    let missing: Vec<JobLanguage> = JobLanguage::ALL
        .iter()
        .copied()
        .filter(|language| {
            files.phrases.iter().any(|(l, _)| l == language)
                != files.vectors.iter().any(|(l, _)| l == language)
        })
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(missing)
    }
}

#[test]
fn a_valid_file_parses_into_rules_and_tokens() {
    let rules = parse(
        PackId("x"),
        &files(
            RULES,
            "# header\n# a comment\n\nx.sex.only\tMen-only\nx.sex.only\tunder {number}\n",
        ),
        None,
    );
    assert_eq!(
        rules.rules,
        [JobRule {
            id: "x.sex.only",
            severity: Severity::Block,
            category: RuleCategory::SexOrGender,
            legal_reference: "A law",
        }]
    );
    let phrases = rules.phrases(JobLanguage::EnUs);
    assert_eq!(phrases.len(), 2);
    assert_eq!(
        phrases[0].tokens,
        [
            PhraseToken::Word("men".into()),
            PhraseToken::Word("only".into())
        ]
    );
    assert_eq!(
        rules.phrases_starting_with(JobLanguage::EnUs, "35").count(),
        0
    );
    assert_eq!(
        rules
            .phrases_starting_with(JobLanguage::EnUs, "under")
            .count(),
        1
    );
    assert!(rules.phrases(JobLanguage::PtBr).is_empty());
}

/// A phrase that starts with `{number}` is a candidate for exactly the words `{number}` matches:
/// the digits of every script, not only ASCII ones.
#[test]
fn a_phrase_starting_with_a_number_is_found_for_the_digits_of_every_script() {
    let rules = parse(
        PackId("x"),
        &files(RULES, "# header\nx.sex.only\t{number} or younger\n"),
        None,
    );
    for word in ["35", "\u{663}\u{665}", "\u{967}\u{968}"] {
        assert_eq!(
            rules.phrases_starting_with(JobLanguage::EnUs, word).count(),
            1,
            "{word:?}"
        );
        assert!(PhraseToken::Number.matches(word), "{word:?}");
    }
    for word in ["", "3a", "or"] {
        assert_eq!(
            rules.phrases_starting_with(JobLanguage::EnUs, word).count(),
            0,
            "{word:?}"
        );
        assert!(!PhraseToken::Number.matches(word), "{word:?}");
    }
}

#[test]
#[should_panic(expected = "listed twice")]
fn a_duplicate_rule_fails() {
    parse(
        PackId("x"),
        &files("# h\nx.a.b\tblock\tage\tL\nx.a.b\twarn\tage\tL\n", "# h\n"),
        None,
    );
}

#[test]
#[should_panic(expected = "listed twice")]
fn a_rule_of_the_baseline_listed_again_fails() {
    let baseline = CountryPackRegistry::baseline_job_rules();
    let id = baseline.rules[0].id;
    let rules: &'static str = Box::leak(format!("# h\n{id}\tblock\tage\tL\n").into_boxed_str());
    parse(PackId("x"), &files(rules, "# h\n"), Some(baseline));
}

#[test]
#[should_panic(expected = "unknown severity")]
fn an_unknown_severity_fails() {
    parse(
        PackId("x"),
        &files("# h\nx.a.b\tfatal\tage\tL\n", "# h\n"),
        None,
    );
}

#[test]
#[should_panic(expected = "unknown category")]
fn an_unknown_category_fails() {
    parse(
        PackId("x"),
        &files("# h\nx.a.b\tblock\tweight\tL\n", "# h\n"),
        None,
    );
}

#[test]
#[should_panic(expected = "malformed line")]
fn a_missing_column_fails() {
    parse(
        PackId("x"),
        &files("# h\nx.a.b\tblock\tage\n", "# h\n"),
        None,
    );
}

#[test]
#[should_panic(expected = "phrase of unknown rule")]
fn a_phrase_of_an_unknown_rule_fails() {
    parse(
        PackId("x"),
        &files(RULES, "# h\nx.other.rule\tmen only\n"),
        None,
    );
}

#[test]
#[should_panic(expected = "has no word")]
fn a_phrase_without_a_word_fails() {
    parse(
        PackId("x"),
        &files(RULES, "# h\nx.sex.only\t{number} - !\n"),
        None,
    );
}

#[test]
#[should_panic(expected = "header comment")]
fn a_file_without_a_header_fails() {
    parse(PackId("x"), &files(RULES, "x.sex.only\tmen only\n"), None);
}

/// A phrase of another pack may name a baseline rule; the vectors may too.
#[test]
fn a_pack_may_name_baseline_rules() {
    let baseline = CountryPackRegistry::baseline_job_rules();
    let id = baseline.rules[0].id;
    let phrases: &'static str = Box::leak(format!("# h\n{id}\tmen only\n").into_boxed_str());
    let rules = parse(PackId("x"), &files(RULES, phrases), Some(baseline));
    assert_eq!(rules.phrases(JobLanguage::EnUs)[0].rule_id, id);
}

/// ADR 0005 §4: `jr1-` and 16 lowercase hexadecimal characters, computed over every pack.
#[test]
fn rules_version_has_its_format_and_covers_every_pack() {
    let version = CountryPackRegistry::rules_version();
    assert_eq!(version.len(), 20, "{version}");
    assert!(version.starts_with("jr1-"), "{version}");
    assert!(
        version[4..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "{version}"
    );
    assert_eq!(version, rules_version_of(&job_rule_files()));
    assert_eq!(version, CountryPackRegistry::rules_version());
}

/// AC 7: `rules_version` changes when any rule, phrase, or data file of any pack changes, or the
/// matcher's version, and stays the same when only a test vector changes.
#[test]
fn rules_version_follows_rules_and_phrases_but_not_vectors() {
    let files = job_rule_files();
    let original = rules_version_of(&files);
    for older in 1..MATCHER_VERSION {
        assert_ne!(rules_version_with(older, &files), original, "{older}");
    }
    assert_eq!(rules_version_with(MATCHER_VERSION, &files), original);
    let append = |text: &str| format!("{text}# one more comment\n");
    for (index, pack) in files.iter().enumerate() {
        for kind in [JobRuleFileKind::Rules, JobRuleFileKind::Phrases] {
            let changed = modified_job_rule_files(&files, index, kind, append);
            assert_ne!(rules_version_of(&changed), original, "{index} {kind:?}");
        }
        let vectors = modified_job_rule_files(&files, index, JobRuleFileKind::Vectors, |text| {
            format!("{text}none\tA brand new vector.\n")
        });
        assert_eq!(rules_version_of(&vectors), original, "{index}");
        if !pack.data.is_empty() {
            let data = modified_job_rule_files(&files, index, JobRuleFileKind::Data, append);
            assert_ne!(rules_version_of(&data), original, "{index}");
        }
    }
    // A change of one phrase, not only an added line.
    let us = files
        .iter()
        .position(|pack| pack.rules.text.contains("us.citizenship.requirement"))
        .unwrap();
    let phrase = modified_job_rule_files(&files, us, JobRuleFileKind::Phrases, |text| {
        text.replace("us citizen\n", "us citizen only\n")
    });
    assert_ne!(rules_version_of(&phrase), original);
    // The order of the packs counts too.
    let mut reversed = files.clone();
    reversed.reverse();
    assert_ne!(rules_version_of(&reversed), original);
}

/// AC 1 and spec §6.2: the pay transparency rule of each pack.
#[test]
fn pay_transparency_per_pack_matches_the_spec() {
    let rule =
        |code: &str| CountryPackRegistry::pay_transparency(CountryCode::parse(code).unwrap());
    let us = rule("US");
    assert_eq!(us.range_required, RangeRequired::BySubdivision);
    assert!(us.remote_requires_range);
    for state in ["US-CA", "US-CO", "US-IL", "US-NY", "US-WA"] {
        assert!(us.subdivisions.contains(&state), "{state}");
    }
    assert!(!us.subdivisions.contains(&"US-TX"));
    for code in ["DE", "FR", "PT"] {
        assert_eq!(rule(code).range_required, RangeRequired::Always, "{code}");
    }
    assert_eq!(rule("BR").range_required, RangeRequired::Never);
    assert_eq!(
        rule("BR").range_recommended_rule,
        Some("br.pay.range_recommended")
    );
    assert_eq!(rule("JP"), PayTransparencyRule::NONE);
    assert_eq!(rule("GB"), PayTransparencyRule::NONE);
}

/// Every pay rule ID a pack uses is a rule of that pack, with the category its finding has.
#[test]
fn every_pay_rule_is_in_its_pack() {
    for pack in CountryPackRegistry::packs() {
        for &country in pack.countries() {
            let rule = pack.pay_transparency(country);
            for (id, category) in [
                (rule.range_required_rule, RuleCategory::Pay),
                (rule.range_recommended_rule, RuleCategory::Pay),
                (rule.subdivision_required_rule, RuleCategory::Location),
            ] {
                if let Some(id) = id {
                    let found = pack.job_rules().rule(id);
                    assert_eq!(found.map(|r| r.category), Some(category), "{id}");
                }
            }
            for code in rule.subdivisions {
                assert_eq!(
                    CountryPackRegistry::subdivision_country(code),
                    Some(country),
                    "{code}"
                );
            }
        }
        // A country of another pack gets nothing from this one.
        let other = CountryCode::parse(if pack.id().as_str() == "us" {
            "BR"
        } else {
            "US"
        })
        .unwrap();
        assert_eq!(pack.pay_transparency(other), PayTransparencyRule::NONE);
    }
}

/// Spec §6.2 as a table of a rule's findings.
#[test]
fn pay_rules_name_the_findings_of_the_spec() {
    let us = CountryPackRegistry::pay_transparency(CountryCode::parse("US").unwrap());
    let facts = |remote, subdivision, has_range| PayFacts {
        remote,
        subdivision,
        has_range,
    };
    assert_eq!(
        us.findings(facts(false, Some("US-CO"), false)),
        ["us.pay.range_required"]
    );
    assert!(us.findings(facts(false, Some("US-CO"), true)).is_empty());
    assert!(us.findings(facts(false, Some("US-TX"), false)).is_empty());
    assert_eq!(
        us.findings(facts(true, None, false)),
        ["us.pay.range_required"]
    );
    assert_eq!(
        us.findings(facts(false, None, false)),
        ["us.location.subdivision_required"]
    );
    assert_eq!(
        us.findings(facts(false, None, true)),
        ["us.location.subdivision_required"]
    );
    let eu = CountryPackRegistry::pay_transparency(CountryCode::parse("DE").unwrap());
    assert_eq!(
        eu.findings(facts(false, None, false)),
        ["eu.pay.range_required"]
    );
    assert!(eu.findings(facts(true, None, true)).is_empty());
    let br = CountryPackRegistry::pay_transparency(CountryCode::parse("BR").unwrap());
    assert_eq!(
        br.findings(facts(false, None, false)),
        ["br.pay.range_recommended"]
    );
    assert!(br.findings(facts(false, None, true)).is_empty());
    assert!(
        PayTransparencyRule::NONE
            .findings(facts(true, None, false))
            .is_empty()
    );
}

#[test]
#[should_panic(expected = "not sorted")]
fn an_unsorted_pay_transparency_list_fails() {
    pay_transparency_subdivisions(
        file("pay_transparency.tsv", "# h\nUS-WA\tlaw\nUS-CA\tlaw\n"),
        &["US-CA", "US-WA"],
    );
}

#[test]
#[should_panic(expected = "not a subdivision")]
fn a_pay_transparency_code_outside_the_pack_fails() {
    pay_transparency_subdivisions(
        file("pay_transparency.tsv", "# h\nUS-ZZ\tlaw\n"),
        &["US-CA", "US-WA"],
    );
}

/// A vector writes an invisible character as an escape, never raw.
#[test]
fn vector_escapes_resolve_and_raw_invisible_characters_are_refused() {
    assert_eq!(unescape_vector("plain text"), "plain text");
    assert_eq!(unescape_vector("m\\u{AD}en"), "m\u{AD}en");
    assert_eq!(unescape_vector("\\u{E0041}x\\\\"), "\u{E0041}x\\");
    for bad in [
        "m\u{AD}en",
        "a\u{200B}b",
        "a\u{7}b",
        "\\x",
        "\\u41",
        "\\u{41",
        "\\u{D800}",
        "\\u{1234567}",
        "\\",
    ] {
        assert!(
            std::panic::catch_unwind(|| unescape_vector(bad)).is_err(),
            "{bad:?}"
        );
    }
}
