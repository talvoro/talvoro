//! The legal guardrail (job requisitions spec §6.2, §6.3, S2 AC 4 to 7).

use proptest::prelude::*;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use super::*;
use crate::country_packs::job_rules::{self, data_lines};
use crate::country_packs::{CountryCode, CountryPack, Currency};
use crate::jobs::{
    AutopilotMode, Criterion, DisqualifyingAnswer, KnockoutQuestion, Location, Requirements,
    Salary, SalaryPeriod, ScorecardTemplate,
};

fn country(code: &str) -> CountryCode {
    CountryCode::parse(code).unwrap()
}

/// A job in `code` written in `language`, titled "Engineer", without a salary, onsite, with no
/// subdivision.
fn job(code: &str, language: JobLanguage) -> JobContent {
    JobContent {
        title: "Engineer".to_owned(),
        language,
        contract_type: None,
        workplace_type: WorkplaceType::Onsite,
        location: Location {
            country: country(code),
            subdivision: None,
            city: None,
        },
        currency: Currency::parse("USD").unwrap(),
        salary: None,
        description: String::new(),
        requirements: Requirements::default(),
        knockout_questions: Vec::new(),
        scorecard_template: ScorecardTemplate::default(),
        autopilot_mode: AutopilotMode::Off,
    }
}

/// [`job`] with a salary range and a subdivision where the pack has a list, so the pay and
/// location rules find nothing.
fn compliant_job(code: &str, language: JobLanguage) -> JobContent {
    let mut content = job(code, language);
    content.salary = Some(Salary {
        min_minor_units: 100_000,
        max_minor_units: 200_000,
        period: SalaryPeriod::Year,
    });
    content.location.subdivision = CountryPackRegistry::subdivisions(country(code))
        .first()
        .map(|code| (*code).to_owned());
    content
}

fn criterion(name: &str, description: &str) -> Criterion {
    Criterion {
        id: Uuid::nil(),
        name: name.to_owned(),
        description: description.to_owned(),
        weight: 100,
        must_have: false,
    }
}

fn question(text: &str) -> KnockoutQuestion {
    KnockoutQuestion {
        id: Uuid::nil(),
        question: text.to_owned(),
        disqualifying_answer: DisqualifyingAnswer::No,
    }
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// The text of `field` between UTF-16 offsets `start` and `end`, or `None` when an offset is
/// not on a character boundary.
fn utf16_slice(field: &str, start: usize, end: usize) -> Option<String> {
    let units = utf16(field);
    if start > end || end > units.len() {
        return None;
    }
    let before = String::from_utf16(&units[..start]).ok()?;
    let slice = String::from_utf16(&units[start..end]).ok()?;
    let after = String::from_utf16(&units[end..]).ok()?;
    (before.len() + slice.len() + after.len() == field.len()).then_some(slice)
}

/// The value of the field at `pointer` of `content`.
fn field<'a>(content: &'a JobContent, pointer: &str) -> &'a str {
    checked_fields(content)
        .into_iter()
        .find(|(p, _)| p == pointer)
        .map(|(_, text)| text)
        .unwrap_or_else(|| panic!("no field {pointer}"))
}

/// Every text finding's offsets fall on character boundaries of its field, and its excerpt is
/// the text between them.
fn assert_offsets(content: &JobContent, report: &ComplianceReport) {
    for finding in &report.findings {
        let Some(text) = &finding.text else { continue };
        let value = field(content, &finding.pointer);
        assert_eq!(
            utf16_slice(value, text.start, text.end).as_deref(),
            Some(text.excerpt.as_str()),
            "{finding:?}"
        );
    }
}

/// Whether the normalized words of `excerpt` are exactly a phrase of `rule_id` in `language`.
fn excerpt_is_a_phrase(excerpt: &str, rule_id: &str, language: JobLanguage) -> bool {
    let words = matcher::words(excerpt);
    CountryPackRegistry::packs().iter().any(|pack| {
        pack.job_rules().phrases(language).iter().any(|phrase| {
            phrase.rule_id == rule_id
                && phrase.tokens.len() == words.len()
                && matcher::matches_at(&phrase.tokens, &words, 0)
        })
    })
}

const PREFIX: &str = "About the rôle 😀.\n";
const SUFFIX: &str = "\nApply now.";

/// AC 4: each pack's committed vectors pass in each language. A "must flag" text produces its
/// rule's finding at the field it is in, with offsets inside the text and an excerpt that is a
/// phrase of the rule; a "must not flag" text produces no finding at all.
#[test]
fn every_pack_passes_its_test_vectors() {
    let baseline = CountryPackRegistry::baseline_job_rules();
    let mut checked = 0;
    for pack in CountryPackRegistry::packs() {
        let code = pack.countries()[0].as_str();
        for &language in JobLanguage::ALL {
            let vectors =
                job_rules::vectors(pack.job_rule_files(), language, pack.job_rules(), baseline);
            for vector in vectors {
                checked += 1;
                let mut content = compliant_job(code, language);
                content.description = format!("{PREFIX}{}{SUFFIX}", vector.text);
                content.requirements.criteria = vec![criterion(&vector.text, "")];
                content.knockout_questions = vec![question(&vector.text)];
                content.location.city = Some(vector.text.clone());
                let report = JobGuardrail::check(&content);
                assert_offsets(&content, &report);
                let context = format!("{} {language} {:?}", pack.id(), vector.text);
                match vector.expected {
                    None => assert!(report.findings.is_empty(), "{context}: {report:?}"),
                    Some(rule_id) => {
                        let offset = utf16(PREFIX).len();
                        let text_end = offset + utf16(&vector.text).len();
                        for (pointer, start, end) in [
                            ("/description", offset, text_end),
                            (
                                "/requirements_json/criteria/0/name",
                                0,
                                utf16(&vector.text).len(),
                            ),
                            (
                                "/knockout_questions/0/question",
                                0,
                                utf16(&vector.text).len(),
                            ),
                            ("/location_city", 0, utf16(&vector.text).len()),
                        ] {
                            let found = report
                                .findings
                                .iter()
                                .find(|f| f.rule_id == rule_id && f.pointer == pointer)
                                .unwrap_or_else(|| panic!("{context}: no {pointer} finding"));
                            let text = found.text.as_ref().expect("a phrase finding");
                            assert!(
                                start <= text.start && text.end <= end,
                                "{context}: {found:?}"
                            );
                            assert!(
                                excerpt_is_a_phrase(&text.excerpt, rule_id, language),
                                "{context}: {found:?}"
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 100, "{checked}");
}

/// A phrase as its file writes it: its pack, language, rule ID, and text.
type SourcePhrase = (
    &'static dyn CountryPack,
    JobLanguage,
    &'static str,
    &'static str,
);

/// The source phrases of every pack and language, as written in the files.
fn source_phrases() -> Vec<SourcePhrase> {
    let mut all = Vec::new();
    for &pack in CountryPackRegistry::packs() {
        for &(language, file) in pack.job_rule_files().phrases {
            for columns in data_lines(file) {
                all.push((pack, language, columns[0], columns[1]));
            }
        }
    }
    all
}

/// A text with `phrase` written out: `{number}` as 42.
fn written(phrase: &str) -> String {
    phrase.replace(matcher::NUMBER_PLACEHOLDER, "42")
}

/// `text` without its accents.
fn without_accents(text: &str) -> String {
    text.nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect()
}

/// AC 7: every phrase of every pack matches as written, without its accents, decomposed, and in
/// uppercase, in every language.
#[test]
fn every_phrase_matches_with_and_without_its_accents() {
    let mut accented = 0;
    for (pack, language, rule_id, phrase) in source_phrases() {
        let code = pack.countries()[0].as_str();
        let text = written(phrase);
        let variants = [
            text.clone(),
            without_accents(&text),
            text.nfd().collect(),
            text.to_uppercase(),
            text.replace(' ', "-"),
        ];
        if variants[1] != text {
            accented += 1;
        }
        for variant in variants {
            let mut content = compliant_job(code, language);
            content.title = variant.clone();
            let report = JobGuardrail::check(&content);
            assert!(
                report
                    .findings
                    .iter()
                    .any(|f| f.rule_id == rule_id && f.pointer == "/title"),
                "{} {language} {rule_id}: {variant:?}",
                pack.id()
            );
        }
    }
    assert!(accented > 20, "{accented} phrases with accents");
}

/// The first phrase of `rule_id` in `language` that has an accent, written out. Read from the
/// pack data, so no non-English text lives in Rust (`CLAUDE.md` §1).
fn accented_phrase(rule_id: &str, language: JobLanguage) -> String {
    source_phrases()
        .into_iter()
        .find(|(_, l, id, phrase)| {
            *l == language && *id == rule_id && without_accents(phrase) != *phrase
        })
        .map(|(_, _, _, phrase)| written(phrase))
        .unwrap_or_else(|| panic!("no accented {language} phrase of {rule_id}"))
}

/// Spec §6.3: a phrase written with its accents matches a text without them, and the reverse.
#[test]
fn accents_never_hide_a_match_in_either_direction() {
    let rule_id = "br.appearance.good_appearance";
    let phrase = accented_phrase(rule_id, JobLanguage::PtBr);
    let mut content = compliant_job("BR", JobLanguage::PtBr);
    for text in [
        format!("Note: {phrase}"),
        format!("Note: {}", without_accents(&phrase)),
        format!("NOTE: {}", phrase.to_uppercase()),
    ] {
        content.title = text.clone();
        let report = JobGuardrail::check(&content);
        assert_eq!(
            report
                .findings
                .iter()
                .map(|f| f.rule_id)
                .collect::<Vec<_>>(),
            [rule_id],
            "{text}"
        );
        assert_eq!(report.findings[0].text.as_ref().unwrap().start, 6);
    }
    // en-US folds too: one path for every language (ADR 0005 §4).
    let mut content = compliant_job("US", JobLanguage::EnUs);
    content.title = "Mén ónly".to_owned();
    assert_eq!(
        JobGuardrail::check(&content).findings[0].rule_id,
        "generic.sex.preference"
    );
}

/// AC 6: the pay rules of spec §6.2.
#[test]
fn pay_rules_give_the_findings_of_the_spec() {
    let rules = |content: &JobContent| -> Vec<(&str, Severity, String)> {
        JobGuardrail::check(content)
            .findings
            .into_iter()
            .map(|f| (f.rule_id, f.severity, f.pointer))
            .collect()
    };
    let block = |id| vec![(id, Severity::Block, PAY_POINTER.to_owned())];

    let mut colorado = job("US", JobLanguage::EnUs);
    colorado.location.subdivision = Some("US-CO".to_owned());
    assert_eq!(rules(&colorado), block("us.pay.range_required"));
    assert!(JobGuardrail::check(&colorado).blocking);

    let mut texas = job("US", JobLanguage::EnUs);
    texas.location.subdivision = Some("US-TX".to_owned());
    assert!(rules(&texas).is_empty());

    let mut remote = job("US", JobLanguage::EnUs);
    remote.workplace_type = WorkplaceType::Remote;
    assert_eq!(rules(&remote), block("us.pay.range_required"));

    let mut eu = job("DE", JobLanguage::EnUs);
    eu.workplace_type = WorkplaceType::Hybrid;
    assert_eq!(rules(&eu), block("eu.pay.range_required"));

    for workplace in [WorkplaceType::Onsite, WorkplaceType::Hybrid] {
        let mut onsite = job("US", JobLanguage::EnUs);
        onsite.workplace_type = workplace;
        onsite.salary = compliant_job("US", JobLanguage::EnUs).salary;
        assert_eq!(
            rules(&onsite),
            [(
                "us.location.subdivision_required",
                Severity::Block,
                LOCATION_POINTER.to_owned()
            )],
            "{workplace}"
        );
    }

    let br = JobGuardrail::check(&job("BR", JobLanguage::PtBr));
    assert_eq!(
        br.findings
            .iter()
            .map(|f| (f.rule_id, f.severity))
            .collect::<Vec<_>>(),
        [("br.pay.range_recommended", Severity::Warn)]
    );
    assert!(!br.blocking);

    for code in ["JP", "GB", "CH"] {
        let mut generic = job(code, JobLanguage::EnUs);
        generic.workplace_type = WorkplaceType::Remote;
        assert!(rules(&generic).is_empty(), "{code}");
    }

    // A pay finding has no offsets and no excerpt.
    let finding = &JobGuardrail::check(&colorado).findings[0];
    assert!(finding.text.is_none());
    assert_eq!(finding.code(), "compliance.us.pay.range_required");
    assert_eq!(finding.category, RuleCategory::Pay);
}

/// The rules of a job's pack apply, and those of another pack do not.
#[test]
fn only_the_baseline_and_the_job_pack_apply() {
    let mut us = compliant_job("US", JobLanguage::EnUs);
    us.title = "Must be a US citizen".to_owned();
    assert_eq!(
        JobGuardrail::check(&us).findings[0].rule_id,
        "us.citizenship.requirement"
    );
    let mut br = compliant_job("BR", JobLanguage::EnUs);
    br.title = "Must be a US citizen".to_owned();
    assert!(JobGuardrail::check(&br).findings.is_empty());
    // A phrase of the other language does not apply.
    let mut pt = compliant_job("US", JobLanguage::PtBr);
    pt.title = "Men only".to_owned();
    assert!(JobGuardrail::check(&pt).findings.is_empty());
}

/// Spec §6.3: the report's fields, codes, sort order, and offsets in UTF-16 code units.
#[test]
fn the_report_lists_findings_in_field_order_with_utf16_offsets() {
    let mut content = job("US", JobLanguage::EnUs);
    content.location.subdivision = Some("US-CO".to_owned());
    content.title = "😀 Men only, digital native".to_owned();
    content.description = "Young and energetic team. Men only.".to_owned();
    content.requirements.criteria = vec![criterion("Leadership", "Christians preferred")];
    // A `warn`: the same question with 18 is a lawful minimum age check (spec P3).
    content.knockout_questions = vec![question("Are you under 30 years old?")];
    let report = JobGuardrail::check(&content);
    type Summary<'a> = (&'a str, &'a str, Option<(usize, usize)>);
    let summary: Vec<Summary<'_>> = report
        .findings
        .iter()
        .map(|f| {
            (
                f.pointer.as_str(),
                f.rule_id,
                f.text.as_ref().map(|t| (t.start, t.end)),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("/title", "generic.sex.preference", Some((3, 11))),
            ("/title", "generic.age.digital_native", Some((13, 27))),
            (
                "/description",
                "generic.age.youth_preference",
                Some((0, 19))
            ),
            ("/description", "generic.sex.preference", Some((26, 34))),
            (
                "/requirements_json/criteria/0/description",
                "generic.religion.preference",
                Some((0, 20))
            ),
            (
                "/knockout_questions/0/question",
                "generic.age.range",
                Some((8, 26))
            ),
            ("/salary_min_cents", "us.pay.range_required", None),
        ]
    );
    assert!(report.blocking);
    assert_eq!(report.rules_version, CountryPackRegistry::rules_version());
    let first = &report.findings[0];
    assert_eq!(first.text.as_ref().unwrap().excerpt, "Men only");
    assert_eq!(first.severity, Severity::Block);
    assert_eq!(first.category, RuleCategory::SexOrGender);
    assert_eq!(
        first.legal_reference,
        "ILO Convention No. 111 (1958), art. 1"
    );
    assert_eq!(first.code(), "compliance.generic.sex.preference");
    assert_offsets(&content, &report);
}

/// ADR 0005 §4: overlapping matches of different rules are all reported, and one rule at one
/// place once.
#[test]
fn overlaps_of_one_rule_are_reported_once() {
    let mut content = compliant_job("US", JobLanguage::EnUs);
    // `must be male` and `male only` are phrases of one rule and share `male`.
    content.title = "Must be male only".to_owned();
    let report = JobGuardrail::check(&content);
    assert_eq!(report.findings.len(), 1, "{report:?}");
    assert_eq!(
        report.findings[0].text.as_ref().unwrap().excerpt,
        "Must be male"
    );
    // Two places, two findings.
    content.title = "Male only; male only".to_owned();
    assert_eq!(JobGuardrail::check(&content).findings.len(), 2);
    // `candidates younger than {number}` (block) and `younger than {number}` (warn) are phrases
    // of two rules: both are reported.
    content.title = "Candidates younger than 30".to_owned();
    let report = JobGuardrail::check(&content);
    assert_eq!(
        report
            .findings
            .iter()
            .map(|f| (f.rule_id, f.severity))
            .collect::<Vec<_>>(),
        [
            ("generic.age.limit", Severity::Block),
            ("generic.age.range", Severity::Warn)
        ],
        "{report:?}"
    );
}

/// Spec §6.3 and P3: a vector that must produce a `warn` finding produces no `block` finding,
/// so wording that may be lawful in context never stops a job.
#[test]
fn a_warn_vector_never_blocks() {
    let baseline = CountryPackRegistry::baseline_job_rules();
    let mut checked = 0;
    for pack in CountryPackRegistry::packs() {
        let code = pack.countries()[0].as_str();
        for &language in JobLanguage::ALL {
            let vectors =
                job_rules::vectors(pack.job_rule_files(), language, pack.job_rules(), baseline);
            for vector in vectors {
                let Some(rule_id) = vector.expected else {
                    continue;
                };
                let rule = [pack.job_rules(), baseline]
                    .iter()
                    .find_map(|set| set.rule(rule_id))
                    .expect("a known rule");
                if rule.severity != Severity::Warn {
                    continue;
                }
                checked += 1;
                let mut content = compliant_job(code, language);
                content.title = vector.text.to_owned();
                let report = JobGuardrail::check(&content);
                assert!(
                    !report.blocking,
                    "{} {language} {:?}: {report:?}",
                    pack.id(),
                    vector.text
                );
            }
        }
    }
    assert!(checked > 15, "{checked}");
}

#[test]
fn a_finding_never_shows_its_excerpt_in_debug_output() {
    let mut content = compliant_job("US", JobLanguage::EnUs);
    content.title = "Men only".to_owned();
    let report = JobGuardrail::check(&content);
    let shown = format!("{report:?}");
    assert!(!shown.contains("Men only"), "{shown}");
    assert!(shown.contains("generic.sex.preference"), "{shown}");
}

/// Spec §6.3: the city is public text, checked when it is set, after the knockout questions and
/// before the pay and location findings.
#[test]
fn the_city_is_checked_when_it_is_set() {
    let mut content = job("US", JobLanguage::EnUs);
    content.location.subdivision = Some("US-CO".to_owned());
    content.location.city = Some("Denver - men only".to_owned());
    content.knockout_questions = vec![question("Men only?")];
    let report = JobGuardrail::check(&content);
    let summary: Vec<(&str, &str, Option<(usize, usize)>)> = report
        .findings
        .iter()
        .map(|f| {
            (
                f.pointer.as_str(),
                f.rule_id,
                f.text.as_ref().map(|t| (t.start, t.end)),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (
                "/knockout_questions/0/question",
                "generic.sex.preference",
                Some((0, 8))
            ),
            ("/location_city", "generic.sex.preference", Some((9, 17))),
            ("/salary_min_cents", "us.pay.range_required", None),
        ]
    );
    assert_eq!(report.findings[1].severity, Severity::Block);
    assert_offsets(&content, &report);
    content.location.city = None;
    assert!(!pointers(&content).contains(&"/location_city".to_owned()));
}

/// A job without any finding is not blocking, and warnings alone are not either.
#[test]
fn warnings_alone_do_not_block() {
    let mut content = compliant_job("US", JobLanguage::EnUs);
    assert_eq!(
        JobGuardrail::check(&content),
        ComplianceReport {
            rules_version: CountryPackRegistry::rules_version().to_owned(),
            findings: Vec::new(),
            blocking: false,
        }
    );
    content.title = "Digital native".to_owned();
    let report = JobGuardrail::check(&content);
    assert_eq!(report.findings.len(), 1);
    assert!(!report.blocking);
}

/// The `block` phrases of the rules that apply to a job of `pack` in `language`, written out.
fn block_phrases(pack: &dyn CountryPack, language: JobLanguage) -> Vec<(&'static str, String)> {
    let baseline = CountryPackRegistry::baseline_job_rules();
    source_phrases()
        .into_iter()
        .filter(|(p, l, rule_id, _)| {
            *l == language
                && (p.id() == pack.id() || p.id() == baseline.pack)
                && [pack.job_rules(), baseline]
                    .iter()
                    .find_map(|set| set.rule(rule_id))
                    .is_some_and(|rule| rule.severity == Severity::Block)
        })
        .map(|(_, _, rule_id, phrase)| (rule_id, written(phrase)))
        .collect()
}

/// Arbitrary text: any characters, with combining marks, emoji, and pieces of phrases mixed in.
fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            any::<char>().prop_map(String::from),
            Just("\u{301}".to_owned()),
            Just("😀".to_owned()),
            Just(" ".to_owned()),
            Just("-".to_owned()),
            Just("men".to_owned()),
            Just("only".to_owned()),
            Just("under".to_owned()),
            Just("35".to_owned()),
            Just("rôle".to_owned()),
            Just("native".to_owned()),
        ],
        0..40,
    )
    .prop_map(|parts| parts.concat())
}

fn arbitrary_job() -> impl Strategy<Value = JobContent> {
    let packs = CountryPackRegistry::packs().len();
    (
        0..packs,
        prop::sample::select(JobLanguage::ALL.to_vec()),
        text(),
        text(),
        prop::collection::vec((text(), text()), 0..3),
        prop::collection::vec(text(), 0..3),
        prop::option::of(text()),
    )
        .prop_map(
            |(pack, language, title, description, criteria, questions, city)| {
                let code = CountryPackRegistry::packs()[pack].countries()[0].as_str();
                let mut content = job(code, language);
                content.title = title;
                content.description = description;
                content.requirements.criteria = criteria
                    .iter()
                    .map(|(name, description)| criterion(name, description))
                    .collect();
                content.knockout_questions = questions.iter().map(|q| question(q)).collect();
                content.location.city = city;
                content
            },
        )
}

/// The pointers of `content`'s checked fields.
fn pointers(content: &JobContent) -> Vec<String> {
    checked_fields(content)
        .into_iter()
        .map(|(pointer, _)| pointer)
        .collect()
}

/// The field at `pointer`, to change it.
fn field_mut<'a>(content: &'a mut JobContent, pointer: &str) -> &'a mut String {
    let parts: Vec<&str> = pointer.split('/').collect();
    match parts[1..] {
        ["title"] => &mut content.title,
        ["description"] => &mut content.description,
        ["requirements_json", "criteria", index, "name"] => {
            &mut content.requirements.criteria[index.parse::<usize>().unwrap()].name
        }
        ["requirements_json", "criteria", index, "description"] => {
            &mut content.requirements.criteria[index.parse::<usize>().unwrap()].description
        }
        ["knockout_questions", index, "question"] => {
            &mut content.knockout_questions[index.parse::<usize>().unwrap()].question
        }
        ["location_city"] => content.location.city.as_mut().unwrap(),
        _ => panic!("{pointer}"),
    }
}

/// Default-ignorable code points: one of each kind the matcher drops, from both ends of its
/// ranges, and tags (two UTF-16 code units).
fn ignorable() -> impl Strategy<Value = char> {
    prop::sample::select(vec![
        '\u{00AD}',
        '\u{034F}',
        '\u{061C}',
        '\u{115F}',
        '\u{1160}',
        '\u{17B4}',
        '\u{180B}',
        '\u{180F}',
        '\u{200B}',
        '\u{200C}',
        '\u{200D}',
        '\u{200E}',
        '\u{202A}',
        '\u{202E}',
        '\u{2060}',
        '\u{2066}',
        '\u{206F}',
        '\u{3164}',
        '\u{FE00}',
        '\u{FE0F}',
        '\u{FEFF}',
        '\u{FFA0}',
        '\u{1BCA0}',
        '\u{1D173}',
        '\u{E0001}',
        '\u{E0041}',
        '\u{E0FFF}',
    ])
}

/// The rule IDs a check of `title` reports in a job of `pack` in `language`.
fn title_rules(pack: &dyn CountryPack, language: JobLanguage, title: &str) -> Vec<&'static str> {
    let mut content = compliant_job(pack.countries()[0].as_str(), language);
    content.title = title.to_owned();
    let report = JobGuardrail::check(&content);
    assert_offsets(&content, &report);
    let mut rules: Vec<&'static str> = report.findings.iter().map(|f| f.rule_id).collect();
    rules.sort_unstable();
    rules.dedup();
    rules
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 256,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// Inserting default-ignorable code points anywhere in any rule phrase changes neither which
    /// rules match nor whether the offsets cover the text, invisible characters included.
    #[test]
    fn invisible_characters_never_change_which_rule_matches(
        phrase_choice in any::<prop::sample::Index>(),
        inserts in prop::collection::vec((any::<prop::sample::Index>(), ignorable()), 1..6),
    ) {
        let phrases = source_phrases();
        let (pack, language, rule_id, phrase) = *phrase_choice.get(&phrases);
        let plain = written(phrase);
        let mut hidden: Vec<char> = plain.chars().collect();
        for (at, c) in inserts {
            let at = at.index(hidden.len() + 1);
            hidden.insert(at, c);
        }
        let hidden: String = hidden.into_iter().collect();
        let expected = title_rules(pack, language, &plain);
        prop_assert!(expected.contains(&rule_id));
        prop_assert_eq!(title_rules(pack, language, &hidden), expected, "{:?}", hidden);
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 512,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// AC 5: for arbitrary job texts the guardrail never panics, every offset falls on a
    /// character boundary of the named field with the excerpt between them, and the report is
    /// the same on every run.
    #[test]
    fn arbitrary_texts_give_sound_and_deterministic_reports(content in arbitrary_job()) {
        let report = JobGuardrail::check(&content);
        for finding in &report.findings {
            if let Some(text) = &finding.text {
                let value = field(&content, &finding.pointer);
                let slice = utf16_slice(value, text.start, text.end);
                prop_assert_eq!(slice.as_deref(), Some(text.excerpt.as_str()));
                prop_assert!(text.start < text.end);
            }
        }
        prop_assert_eq!(
            report.blocking,
            report.findings.iter().any(|f| f.severity == Severity::Block)
        );
        prop_assert_eq!(&JobGuardrail::check(&content), &report);
        prop_assert_eq!(&JobGuardrail::check(&content.clone()), &report);
    }

    /// AC 5: inserting a `block` phrase of an applicable rule into any checked field, between
    /// spaces, yields a `block` finding of that rule at that field.
    #[test]
    fn an_inserted_block_phrase_is_found_at_its_field(
        content in arbitrary_job(),
        field_choice in any::<prop::sample::Index>(),
        phrase_choice in any::<prop::sample::Index>(),
        split in any::<prop::sample::Index>(),
    ) {
        let mut content = content;
        let pack = CountryPackRegistry::for_country(content.location.country);
        let phrases = block_phrases(pack, content.language);
        prop_assert!(!phrases.is_empty());
        let (rule_id, phrase) = phrase_choice.get(&phrases).clone();
        let pointer = field_choice.get(&pointers(&content)).clone();
        let value = field_mut(&mut content, &pointer);
        let boundaries: Vec<usize> = value
            .char_indices()
            .map(|(at, _)| at)
            .chain([value.len()])
            .collect();
        let at = *split.get(&boundaries);
        *value = format!("{} {phrase} {}", &value[..at], &value[at..]);
        let report = JobGuardrail::check(&content);
        prop_assert!(report.blocking);
        prop_assert!(
            report.findings.iter().any(|f| f.pointer == pointer
                && f.rule_id == rule_id
                && f.severity == Severity::Block),
            "{} not found at {}", rule_id, pointer
        );
    }
}
