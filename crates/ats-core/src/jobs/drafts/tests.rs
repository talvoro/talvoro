use proptest::prelude::*;

use super::*;

fn br() -> ContentInput {
    ContentInput::new(
        "Backend engineer".to_owned(),
        CountryCode::parse("BR").unwrap(),
        Currency::parse("BRL").unwrap(),
    )
}

fn codes(input: ContentInput) -> Vec<(String, &'static str)> {
    validate(input)
        .unwrap_err()
        .into_iter()
        .map(|issue| (issue.pointer, issue.code))
        .collect()
}

fn has(input: ContentInput, pointer: &str, code: &str) {
    let found = codes(input);
    assert!(
        found.iter().any(|(p, c)| p == pointer && *c == code),
        "{pointer} {code}: {found:?}"
    );
}

fn criterion(name: &str, weight: i64) -> CriterionInput {
    CriterionInput {
        id: None,
        name: name.to_owned(),
        description: String::new(),
        weight,
        must_have: false,
    }
}

#[test]
fn a_draft_needs_only_a_title_and_takes_the_defaults() {
    let content = validate(br()).unwrap();
    assert_eq!(content.title, "Backend engineer");
    assert_eq!(content.language, JobLanguage::EnUs);
    assert_eq!(content.workplace_type, WorkplaceType::Onsite);
    assert_eq!(content.location.country.as_str(), "BR");
    assert_eq!(content.currency.as_str(), "BRL");
    assert_eq!(content.salary, None);
    assert_eq!(content.contract_type, None);
    assert!(content.requirements.criteria.is_empty());
    assert_eq!(content.autopilot_mode, AutopilotMode::Off);
    assert_eq!(validate(content.to_input()).unwrap(), content);
}

#[test]
fn the_title_is_trimmed_and_has_1_to_200_characters() {
    let mut input = br();
    input.title = "  Data analyst \n".to_owned();
    assert_eq!(validate(input).unwrap().title, "Data analyst");
    for title in ["", "   ", &"x".repeat(201)] {
        let mut input = br();
        input.title = title.to_owned();
        has(input, "/title", "title.invalid_length");
    }
    let mut input = br();
    input.title = "é".repeat(200);
    assert!(validate(input).is_ok());
}

/// S1 AC 4: the contract type must be one of the pack of the location's country, also after
/// a change of the country, unless the same change sets a valid one or none.
#[test]
fn the_contract_type_belongs_to_the_pack_of_the_country() {
    let mut input = br();
    input.contract_type = Some("clt".to_owned());
    let content = validate(input).unwrap();
    assert_eq!(content.contract_type.as_deref(), Some("clt"));

    let mut moved = content.to_input();
    moved.location_country_code = "US".to_owned();
    has(moved.clone(), "/contract_type", "contract_type.not_in_pack");
    moved.contract_type = Some("full_time".to_owned());
    assert!(validate(moved.clone()).is_ok());
    moved.contract_type = None;
    assert!(validate(moved).is_ok());

    for (country, kind) in [("DE", "full_time"), ("US", "permanent"), ("JP", "clt")] {
        let mut input = br();
        input.location_country_code = country.to_owned();
        input.contract_type = Some(kind.to_owned());
        has(input, "/contract_type", "contract_type.not_in_pack");
    }
    let mut input = br();
    input.location_country_code = "XX".to_owned();
    has(
        input,
        "/location_country_code",
        "location_country_code.unknown",
    );
}

/// S1 AC 5: subdivisions from the committed list of the job's country.
#[test]
fn subdivisions_come_from_the_country_list() {
    let mut input = br();
    input.location_subdivision_code = Some("BR-SP".to_owned());
    input.location_city = Some("  São Paulo ".to_owned());
    let content = validate(input).unwrap();
    assert_eq!(content.location.subdivision.as_deref(), Some("BR-SP"));
    assert_eq!(content.location.city.as_deref(), Some("São Paulo"));

    let mut other = br();
    other.location_subdivision_code = Some("US-CO".to_owned());
    has(
        other,
        "/location_subdivision_code",
        "location_subdivision_code.not_in_country",
    );
    for unknown in ["BR-ZZ", "br-sp", "SP", ""] {
        let mut input = br();
        input.location_subdivision_code = Some(unknown.to_owned());
        has(
            input,
            "/location_subdivision_code",
            "location_subdivision_code.unknown",
        );
    }
    // A country without a list has no subdivision at all.
    let mut input = br();
    input.location_country_code = "JP".to_owned();
    input.location_subdivision_code = Some("JP-13".to_owned());
    has(
        input,
        "/location_subdivision_code",
        "location_subdivision_code.unknown",
    );
    for city in ["", "  ", &"x".repeat(121)] {
        let mut input = br();
        input.location_city = Some(city.to_owned());
        has(input, "/location_city", "location_city.invalid_length");
    }
}

/// S1 AC 5: each salary problem has its own code.
#[test]
fn salary_problems_have_distinct_codes() {
    let salary = |min: Option<i64>, max: Option<i64>, period: Option<SalaryPeriod>| {
        let mut input = br();
        input.salary_min = min;
        input.salary_max = max;
        input.salary_period = period;
        input
    };
    let month = Some(SalaryPeriod::Month);
    let ok = validate(salary(Some(500_000), Some(800_000), month)).unwrap();
    assert_eq!(
        ok.salary,
        Some(Salary {
            min_minor_units: 500_000,
            max_minor_units: 800_000,
            period: SalaryPeriod::Month,
        })
    );
    // Equal bounds state a fixed pay; the bounds of the range are allowed.
    assert!(validate(salary(Some(7), Some(7), month)).is_ok());
    assert!(validate(salary(Some(0), Some(MAX_SALARY_MINOR_UNITS), month)).is_ok());

    has(
        salary(Some(1), None, month),
        "/salary_max_cents",
        "salary.incomplete",
    );
    has(
        salary(None, Some(1), month),
        "/salary_min_cents",
        "salary.incomplete",
    );
    has(
        salary(Some(9), Some(8), month),
        "/salary_min_cents",
        "salary.min_above_max",
    );
    has(
        salary(Some(-1), Some(8), month),
        "/salary_min_cents",
        "salary.out_of_range",
    );
    has(
        salary(Some(1), Some(MAX_SALARY_MINOR_UNITS + 1), month),
        "/salary_max_cents",
        "salary.out_of_range",
    );
    has(
        salary(Some(1), Some(2), None),
        "/salary_period",
        "salary_period.required",
    );
    has(
        salary(None, None, month),
        "/salary_period",
        "salary_period.without_salary",
    );
    let mut input = br();
    input.currency = "ABC".to_owned();
    has(input, "/currency", "currency.unknown");
    // The currency may differ from the unit's.
    let mut input = br();
    input.currency = "JPY".to_owned();
    assert_eq!(validate(input).unwrap().currency.as_str(), "JPY");
}

#[test]
fn the_description_has_at_most_20000_characters() {
    let mut input = br();
    input.description = "a\n\n- b ".repeat(2_000);
    assert!(validate(input).is_ok());
    let mut input = br();
    input.description = "x".repeat(MAX_DESCRIPTION_CHARS + 1);
    has(input, "/description", "description.too_long");
}

/// S1 AC 6: criteria IDs are assigned, there are 0 to 20, and the weights from 1 to 100 sum to
/// exactly 100. The weights are kept as given.
#[test]
fn criteria_get_ids_and_weights_that_sum_to_100() {
    let mut input = br();
    input.criteria = vec![criterion("Rust", 60), criterion("SQL", 40)];
    let content = validate(input).unwrap();
    let criteria = &content.requirements.criteria;
    assert_eq!(
        criteria.iter().map(|c| c.weight).collect::<Vec<_>>(),
        [60, 40]
    );
    assert_ne!(criteria[0].id, criteria[1].id);
    // Stored IDs are kept.
    assert_eq!(validate(content.to_input()).unwrap(), content);

    let mut input = br();
    input.criteria = vec![criterion("A", 50), criterion("B", 30), criterion("C", 30)];
    has(
        input,
        "/requirements_json/criteria",
        "requirements.weights_sum",
    );
    for weight in [0, 101, -5] {
        let mut input = br();
        input.criteria = vec![criterion("A", weight), criterion("B", 100 - weight)];
        has(
            input,
            "/requirements_json/criteria/0/weight",
            "criterion.weight_out_of_range",
        );
    }
    let mut input = br();
    input.criteria = (0..21).map(|_| criterion("A", 5)).collect();
    has(
        input,
        "/requirements_json/criteria",
        "requirements.too_many",
    );
    let mut input = br();
    input.criteria = (0..20).map(|_| criterion("A", 5)).collect();
    assert!(validate(input).is_ok());
    let mut input = br();
    input.criteria = vec![criterion(" ", 100)];
    has(
        input,
        "/requirements_json/criteria/0/name",
        "criterion.name_invalid_length",
    );
    let mut input = br();
    let mut long = criterion("A", 100);
    long.description = "x".repeat(501);
    input.criteria = vec![long];
    has(
        input,
        "/requirements_json/criteria/0/description",
        "criterion.description_too_long",
    );
    // Weights at the ends of `i64` are refused, never summed into an overflow.
    for weights in [
        vec![i64::MAX, i64::MAX],
        vec![i64::MIN, i64::MIN],
        vec![i64::MAX, 1],
        vec![i64::MIN, -1],
        vec![i64::MAX, i64::MIN + 101],
    ] {
        let mut input = br();
        input.criteria = weights.iter().map(|&w| criterion("A", w)).collect();
        has(
            input,
            "/requirements_json/criteria/0/weight",
            "criterion.weight_out_of_range",
        );
    }
    let mut input = br();
    input.criteria = vec![criterion("A", i64::MAX), criterion("B", i64::MAX)];
    has(
        input,
        "/requirements_json/criteria",
        "requirements.weights_sum",
    );
    let id = Uuid::new_v4();
    let mut input = br();
    input.criteria = vec![criterion("A", 50), criterion("B", 50)];
    input.criteria[0].id = Some(id);
    input.criteria[1].id = Some(id);
    has(
        input,
        "/requirements_json/criteria/1/id",
        "criterion.duplicate_id",
    );
}

#[test]
fn knockout_questions_and_the_scorecard_follow_their_limits() {
    let question = |text: &str| KnockoutQuestionInput {
        id: None,
        question: text.to_owned(),
        disqualifying_answer: DisqualifyingAnswer::No,
    };
    let mut input = br();
    input.knockout_questions = vec![question("Do you have a work permit?")];
    let content = validate(input).unwrap();
    assert_eq!(content.knockout_questions.len(), 1);
    let mut input = br();
    input.knockout_questions = (0..11).map(|_| question("Q?")).collect();
    has(input, "/knockout_questions", "knockout_questions.too_many");
    let mut input = br();
    input.knockout_questions = vec![question(&"x".repeat(301))];
    has(
        input,
        "/knockout_questions/0/question",
        "knockout_question.invalid_length",
    );

    let criterion_id = Uuid::new_v4();
    let attribute = |criterion_id: Option<Uuid>| AttributeInput {
        id: None,
        name: "Communication".to_owned(),
        description: String::new(),
        criterion_id,
    };
    let mut input = br();
    let mut linked = criterion("Rust", 100);
    linked.id = Some(criterion_id);
    input.criteria = vec![linked];
    input.scorecard_attributes = vec![attribute(Some(criterion_id)), attribute(None)];
    let content = validate(input).unwrap();
    assert_eq!(
        content.scorecard_template.attributes[0].criterion_id,
        Some(criterion_id)
    );
    // The criterion must be one of this job's.
    let mut input = br();
    input.scorecard_attributes = vec![attribute(Some(Uuid::new_v4()))];
    has(
        input,
        "/scorecard_template/attributes/0/criterion_id",
        "scorecard_attribute.unknown_criterion",
    );
    let mut input = br();
    input.scorecard_attributes = (0..21).map(|_| attribute(None)).collect();
    has(
        input,
        "/scorecard_template/attributes",
        "scorecard.too_many",
    );
    let mut input = br();
    let mut unnamed = attribute(None);
    unnamed.name = String::new();
    unnamed.description = "x".repeat(501);
    input.scorecard_attributes = vec![unnamed];
    let found = codes(input);
    assert!(found.contains(&(
        "/scorecard_template/attributes/0/name".to_owned(),
        "scorecard_attribute.name_invalid_length"
    )));
    assert!(found.contains(&(
        "/scorecard_template/attributes/0/description".to_owned(),
        "scorecard_attribute.description_too_long"
    )));
}

#[test]
fn only_autopilot_off_is_available() {
    for mode in ["assist", "auto", "", "OFF"] {
        let mut input = br();
        input.autopilot_mode = mode.to_owned();
        has(input, "/autopilot_mode", "autopilot_mode.unavailable");
    }
}

#[test]
fn every_issue_is_reported_at_once() {
    let mut input = br();
    input.title = String::new();
    input.currency = "???".to_owned();
    input.autopilot_mode = "auto".to_owned();
    assert_eq!(codes(input).len(), 3);
}

fn opening(id: Option<JobOpeningId>, date: Option<&str>) -> OpeningInput {
    OpeningInput {
        id,
        target_start_date: date.map(str::to_owned),
    }
}

#[test]
fn a_replacement_keeps_adds_and_removes_openings() {
    let (a, b, c) = (
        JobOpeningId::new(),
        JobOpeningId::new(),
        JobOpeningId::new(),
    );
    let current = [
        CurrentOpening {
            id: a,
            status: OpeningStatus::Open,
        },
        CurrentOpening {
            id: b,
            status: OpeningStatus::Cancelled,
        },
        CurrentOpening {
            id: c,
            status: OpeningStatus::Filled,
        },
    ];
    let plan = plan_openings(
        &current,
        vec![
            opening(Some(a), Some("2027-02-01")),
            opening(Some(c), None),
            opening(None, None),
        ],
        "",
    )
    .unwrap();
    assert_eq!(
        plan.keep,
        [(a, Some("2027-02-01".parse().unwrap())), (c, None)]
    );
    assert_eq!(plan.add, [None]);
    assert_eq!(plan.remove, [b]);

    let codes = |requested: Vec<OpeningInput>| -> Vec<(String, &'static str)> {
        plan_openings(&current, requested, "")
            .unwrap_err()
            .into_iter()
            .map(|i| (i.pointer, i.code))
            .collect()
    };
    assert_eq!(
        codes(vec![opening(Some(a), None)]),
        [("".to_owned(), "openings.filled_removed")]
    );
    assert_eq!(
        codes(vec![]),
        [
            ("".to_owned(), "openings.count"),
            ("".to_owned(), "openings.filled_removed")
        ]
    );
    assert!(
        codes(
            (0..101)
                .map(|_| opening(None, None))
                .chain([opening(Some(c), None)])
                .collect()
        )
        .contains(&("".to_owned(), "openings.count"))
    );
    assert!(
        codes(vec![opening(Some(c), None), opening(Some(c), None)])
            .contains(&("/1/id".to_owned(), "opening.duplicate_id"))
    );
    assert!(
        codes(vec![
            opening(Some(c), None),
            opening(Some(JobOpeningId::new()), None)
        ])
        .contains(&("/1/id".to_owned(), "opening.unknown_id"))
    );
    for bad in [
        "2027-2-1",
        "2027-02-30",
        "tomorrow",
        "2027-02-01T00:00:00",
        "0000-01-01",
        "-000001-01-01",
    ] {
        assert!(
            codes(vec![opening(Some(c), Some(bad))]).contains(&(
                "/0/target_start_date".to_owned(),
                "opening.target_start_date_invalid"
            )),
            "{bad}"
        );
    }
    // A new job's openings: none exist yet.
    let plan = plan_openings(&[], vec![opening(None, Some("2027-01-04"))], "/openings").unwrap();
    assert_eq!(plan.add, [Some("2027-01-04".parse().unwrap())]);
    let issues = plan_openings(&[], vec![opening(Some(a), None)], "/openings").unwrap_err();
    assert_eq!(issues[0].pointer, "/openings/0/id");
}

proptest! {
    #[test]
    fn cursors_round_trip(micros in 0i64..4_000_000_000_000_000, id in any::<u128>()) {
        let cursor = ListCursor {
            created_at: Timestamp::from_microsecond(micros).unwrap(),
            id: JobId::from_uuid(Uuid::from_u128(id)),
        };
        prop_assert_eq!(ListCursor::decode(&cursor.encode()), Some(cursor));
    }

    /// Any signed weights: validation never panics, and the criteria pass exactly when there are
    /// at most 20, each weight is from 1 to 100, and they sum to 100.
    #[test]
    fn any_weights_are_checked_without_overflow(
        weights in proptest::collection::vec(
            prop_oneof![any::<i64>(), 1i64..=100, Just(i64::MAX), Just(i64::MIN)],
            0..24,
        ),
    ) {
        let mut input = br();
        input.criteria = weights.iter().map(|&w| criterion("A", w)).collect();
        let valid = weights.len() <= 20
            && weights.iter().all(|w| (1..=100).contains(w))
            && (weights.is_empty() || weights.iter().sum::<i64>() == 100);
        prop_assert_eq!(validate(input).is_ok(), valid);
    }

    /// Validation never panics and never echoes a submitted text in an issue.
    #[test]
    fn issues_never_echo_submitted_text(
        title in "\\PC{0,250}",
        city in proptest::option::of("\\PC{0,130}"),
        weight in -200i64..300,
    ) {
        let mut input = br();
        input.title = format!("{title}zqxj");
        input.location_city = city.clone().map(|c| format!("{c}zqxj"));
        input.criteria = vec![criterion("zqxj", weight)];
        if let Err(issues) = validate(input) {
            for issue in issues {
                prop_assert!(!issue.message.contains("zqxj"));
                prop_assert!(!issue.pointer.contains("zqxj"));
            }
        }
    }
}

#[test]
fn a_bidi_override_in_a_title_is_refused() {
    // U+202E makes "evil\u{202E}fdp.exe" display as "evilexe.pdf".
    for title in ["evil\u{202E}fdp.exe", "a\u{2066}b", "a\u{202A}b"] {
        let mut input = br();
        input.title = title.to_owned();
        has(input, "/title", "title.control_characters");
    }
}

#[test]
fn every_free_text_field_refuses_control_characters() {
    for bad in [
        "a\u{0}b",
        "a\u{7}b",
        "a\u{1B}[31mb",
        "a\u{85}b",
        "a\u{202E}b",
    ] {
        let mut input = br();
        input.title = bad.to_owned();
        input.location_city = Some(bad.to_owned());
        input.description = bad.to_owned();
        input.criteria = vec![CriterionInput {
            description: bad.to_owned(),
            ..criterion(bad, 100)
        }];
        input.knockout_questions = vec![KnockoutQuestionInput {
            id: None,
            question: bad.to_owned(),
            disqualifying_answer: DisqualifyingAnswer::No,
        }];
        input.scorecard_attributes = vec![AttributeInput {
            id: None,
            name: bad.to_owned(),
            description: bad.to_owned(),
            criterion_id: None,
        }];
        let mut found = codes(input);
        found.sort();
        assert_eq!(
            found,
            vec![
                ("/description".to_owned(), "description.control_characters"),
                (
                    "/knockout_questions/0/question".to_owned(),
                    "knockout_question.control_characters"
                ),
                (
                    "/location_city".to_owned(),
                    "location_city.control_characters"
                ),
                (
                    "/requirements_json/criteria/0/description".to_owned(),
                    "criterion.description_control_characters"
                ),
                (
                    "/requirements_json/criteria/0/name".to_owned(),
                    "criterion.name_control_characters"
                ),
                (
                    "/scorecard_template/attributes/0/description".to_owned(),
                    "scorecard_attribute.description_control_characters"
                ),
                (
                    "/scorecard_template/attributes/0/name".to_owned(),
                    "scorecard_attribute.name_control_characters"
                ),
                ("/title".to_owned(), "title.control_characters"),
            ],
            "{bad:?}"
        );
    }
}

#[test]
fn single_line_fields_refuse_line_breaks_and_descriptions_keep_them() {
    for bad in ["a\nb", "a\tb", "a\rb"] {
        let mut input = br();
        input.title = bad.to_owned();
        has(input, "/title", "title.control_characters");
    }
    let text = "Line one.\r\n\tLine two.\n";
    let mut input = br();
    input.description = text.to_owned();
    input.criteria = vec![CriterionInput {
        description: text.to_owned(),
        ..criterion("Rust", 100)
    }];
    input.scorecard_attributes = vec![AttributeInput {
        id: None,
        name: "Design".to_owned(),
        description: text.to_owned(),
        criterion_id: None,
    }];
    let content = validate(input).unwrap();
    assert_eq!(content.description, text);
    assert_eq!(content.requirements.criteria[0].description, text);
    assert_eq!(content.scorecard_template.attributes[0].description, text);
}

proptest! {
    /// Whatever text a field gets, validation either refuses it or keeps no character Postgres
    /// refuses (NUL) and no bidi control.
    #[test]
    fn accepted_text_has_no_control_character(title in "\\PC{0,4}[\\x00-\\x1f\\x7f\u{202a}-\u{202e}\u{2066}-\u{2069}]?\\PC{0,4}") {
        let mut input = br();
        input.title = title;
        if let Ok(content) = validate(input) {
            let refused = |c: char| {
                c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
            };
            let kept_refused = content.title.chars().any(refused);
            prop_assert!(!kept_refused, "{:?}", content.title);
        }
    }
}
