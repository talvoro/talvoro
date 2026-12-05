# Job Calibration with Anonymized Reference Profiles

- **Status:** Draft. Slices S1 to S5 are ready to file once this spec is merged. Every slice builds on ATS-006 (`docs/specs/resume-parsing-matching-and-explainability.md`, pull request #69), which is not on `main` yet (§11.4). Every backend slice builds on the architecture decisions B1 to B7 (§11.2), which the CTO answers in an ADR before that slice's own code starts.
- **Edition:** Community Edition (`AGPL-3.0-only`: `ats-core`, `ats-api`, `ats-workers`, `frontend/`) for every requirement (§8). Every slice builds and passes tests in both editions, and both editions serve one OpenAPI contract.
- **Epic:** ATS-020. Depends on ATS-006 + ATS-018 + ATS-019 (the match score and the explanation layer), ATS-003 (`docs/specs/job-requisitions.md`, ADR 0005: jobs, criteria, `normalize_weights`, the legal guardrail), ATS-002 + ATS-017 (`docs/specs/consent-privacy-and-ai-audit.md`, ADR 0004), and ATS-001 (`docs/specs/multi-tenant-workspaces.md`, ADR 0003).
- **Security-sensitive.** This spec handles personal data of people who are not candidates (the reference profiles), a mandatory anonymization step before any AI call, and a change to candidate scoring. It gets one adversarial review on its pull request, before any code.

## 1. Why

A job description says "strong backend skills" and the match score has little to work with. A hiring manager knows exactly what good looks like: the two engineers already doing the job well. Today that knowledge stays in their head, or it reaches the ATS as a pasted resume, with the person's name, age, school, and photo, which then shapes the search for "more people like them". That is how bias gets copied.

Talvoro lets a hiring manager anchor a job to one to three **reference profiles**: the resume of a current high performer (an internal profile), or a written description of the ideal person (a model profile). Before any AI sees a reference profile, a deterministic pipeline in Talvoro removes the person's name, contact details, age, gender markers, photo, and, where the Country Pack says so, the schools they attended. A person checks the anonymized text and can remove more. Only then does the AI read it, to infer the skills and domain criteria the references share. A recruiter sees every inferred criterion with how many references support it, chooses which ones to use and how much they weigh, and submits them; a second person approves. Only that approval changes how candidates are scored: the job's target criteria gain the approved ones, explanations are generated again, and the job's ranking is recomputed, with a before-and-after view of every move.

This epic delivers:

- **reference profiles**: attach 1 to 3 internal or model profiles to a job, by file (PDF, DOCX) or text;
- **the anonymization pipeline**: deterministic removal of personal data before anything is stored, embedded, or sent to a provider, a review step where a person can remove more, and a property test that proves no planted personal data reaches any AI input;
- **inferred criteria**: the skills and domain criteria the references share, with their support, checked by the legal guardrail;
- **the approval screen**: a recruiter selects and weighs the inferred criteria, and approving updates the job's target criteria, invalidates explanations, and re-ranks the job's applications, with a ranking diff.

## 2. Scope

The epic's acceptance criteria (the epics pack) and nothing more. Anything beyond them is in §12, Phase 2.

1. **Reference profiles (CE).** API and UI on the job page, from the moment a job exists (a new job is a `draft`, so this covers creation and editing), to attach 1 to 3 reference profiles of kind `internal` or `model`, by PDF, DOCX, or plain text, and to delete them.
2. **Anonymization pipeline (CE).** Mandatory and deterministic: name, gender markers, age and date of birth, photo, and contact details are removed, and educational institutions when the job's Country Pack is configured to remove them, **before** the text is stored, embedded, or used to infer criteria. A person reviews the anonymized text and confirms it before any AI call.
3. **Inferred criteria (CE).** Per reference profile, the skills and implicit domain criteria an AI extracts from the anonymized text, with reference embeddings; per job, a deterministic proposal of up to 10 criteria with their support, checked by the legal guardrail.
4. **Explicit approval (CE).** A screen that shows the inferred criteria before anything changes; on approval, the job's target criteria (its target vector) are updated, its explanation caches are invalidated, and its applications are re-ranked.
5. **Verification (CE).** The canary property test (§6.9) and the Playwright journey (§9, S5).

## 3. Out of scope

- **Automatic rejection, hiding, or moving of any application.** Calibration changes the match score only. ATS-006's rules hold: a score never moves, hides, rejects, or reorders an application on the board (ATS-006 §3, P1).
- **Changing the job's own content.** Calibration never edits the description, the criteria in `requirements_json`, or anything else a candidate or the public sees on the job, so it needs no new requisition approval (P3).
- **Reference profiles of candidates.** A reference profile is never linked to a candidate record, and a candidate's resume cannot be selected as one in this epic (§12).
- **A preview of the re-ranking before approval** (§12). The approval screen shows what will be used; the ranking diff shows what changed once it ran.
- Everything listed in §12 (Phase 2).

## 4. Conventions for every slice

Everything in §4 of the shared core spec, the multi-tenant spec, the consent and privacy spec, the job requisitions spec, and the ATS-006 spec applies: typed configuration, no PII in logs, the injectable clock, no `sleep`, tenant-owned tables under forced row-level security with the schema test, `TenantTx` only through `AuthContext`, the cross-tenant proptest extended in every slice that adds a tenant table or an operation, `404` for another organization's IDs, `403` inside the caller's organization, integer per mille arithmetic for scores, and UTF-16 offsets. In addition:

- **Typed IDs.** `ReferenceProfileId`, `JobCalibrationId`, and `CalibrationCriterionId` are distinct newtypes over UUID.
- **Business-unit-owned.** Every table of this epic belongs to one business unit; every route is under `/v1/business-units/{business_unit_id}/jobs/{job_id}/…` (`…` below). Repository functions take `(&mut TenantTx, BusinessUnitId, …)` and filter on both columns (REL-01).
- **A reference profile is personal data of a person who is not a candidate** (usually an employee). The original file, its extracted text before anonymization, and the redaction terms (§6.2) exist only in memory during the upload request: they are never written to the database, the object store, a job payload, a log, a metric label, `audit_logs`, or a Problem Details body (B1). Only the anonymized text is stored.
- **Anonymized text is still treated as sensitive.** The anonymized text, inferred skill names, and redaction terms never appear in logs, metric labels, Problem Details, `audit_logs` details, or job payloads. Job payloads carry IDs only. The frontend renders it as text nodes, never HTML or Markdown.
- **Only `AnonymizedText` reaches a provider (B2).** Every gateway call of this epic takes its reference input from an `AnonymizedText`, a type only the anonymizer (§6.2) and the manual redaction (§7.1) construct. A `String` cannot be passed instead (compile-time, checked by a `trybuild` test).
- **No consent guard for reference profiles.** The reference person is not a candidate, so `require_active_consent` does not apply to their profile; the uploader's attestation (§7.1) records the lawful basis instead. Every step that touches candidates (re-scoring, explanations) keeps ATS-006's consent guard unchanged.
- **Country rules live in the packs** (REL-06). The anonymization word lists and the institution setting live in `crates/ats-core/src/country_packs/<id>/`; Portuguese words are allowed there and only there (`CLAUDE.md` §1).
- **JSON columns** (`redactions`, `extraction`, `proposal`, `criteria`) are typed in Rust, with `#[serde(default)]` on every optional member (REL-02) and unknown members rejected on write.
- **The fake provider answers by rule in tests** (ATS-006 A9): `calibration.extract` derives its answer from the request (B7), so end-to-end tests run with no key and no network.
- **Problem types.** No new type. Reused: `validation-failed`, `forbidden`, `not-found`, `conflict`, `unsupported-file` and `payload-too-large` (added by ATS-005 S2), `job-state-conflict`, `self-approval-not-allowed` (added by ATS-003 S3), `ai-not-configured` (added by ATS-003 S4), `rate-limited`, and `upstream-failed`. ATS-006 S1, which S1 waits for, depends on both of those slices, so both types are on `main` before S1 starts (§11.4). Codes in `errors[].code` are listed with each operation.

## 5. Data model

Column lists are the product contract. The ADR may add technical columns.

### 5.1 `job_reference_profiles` (CE, S1)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id` | uuid | Composite foreign key to `jobs`; row-level security. |
| `kind` | text | `internal` (a real person's resume) or `model` (a description written for the job). |
| `label` | text | Generated by the server, never by a user: "Reference {n}", with `n` the lowest number from 1 to 3 that no other profile of the job carries (unique per job). The upload has no label field, so no free text a person typed can identify the referenced person through it (§7.1). |
| `input_format` | text | `pdf`, `docx`, or `text`. |
| `status` | text | `awaiting_review`, `confirmed`, `extracted`, or `failed` (§6.1). |
| `anonymized_text` | text | The output of §6.2, at most 50,000 characters. Sensitive (§4). |
| `redactions` | jsonb | `[ { category, start, end, source } ]`: each placeholder in `anonymized_text` (§6.2), `source` `rule` or `manual`. |
| `anonymizer_version` | text | The version of the rules and lists that produced it (`an1-` and 16 hexadecimal characters of their hash, like the guardrail's `rules_version`). |
| `warning_codes` | text[] | `no_header_detected`, `no_redaction_terms` (§6.2). |
| `no_real_person_attested` | boolean | True when a `model` profile was uploaded without redaction terms and the uploader attested it describes no real person (§7.1). Never true for `internal`. |
| `extraction` | jsonb, nullable | The validated AI extraction (§6.4). Set on `extracted`. |
| `failure_code` | text, nullable | Set on `failed` (§6.4). |
| `attested_by` | uuid | The user who attested the lawful basis (§7.1). |
| `confirmed_by`, `confirmed_at` | uuid, timestamptz, nullable | The user who confirmed the anonymized text. |
| `created_by`, `created_at`, `updated_at` | | |

At most 3 rows per job (a partial count enforced in the insert transaction under a lock on the job row).

### 5.2 `reference_skill_embeddings` (CE, S2)

`organization_id`, `business_unit_id`, `reference_profile_id` (composite foreign key, `ON DELETE CASCADE`), `item_index` (the position of the skill or domain in `extraction`), `text_digest`, `model`, `dimensions`, `embedding` (`vector`, as ATS-006 A4). Primary key `(reference_profile_id, item_index, model)`. The **reference embeddings**: reused only while `text_digest`, `model`, and `dimensions` equal the current ones.

### 5.3 `job_calibrations` (CE, S2; approval S3)

One row per inference run. A job has at most one row `inferring`, `proposed`, or `submitted` (partial unique index) and at most one row `approved` (partial unique index).

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id` | uuid | Composite foreign key; row-level security. |
| `status` | text | `inferring`, `proposed`, `submitted`, `failed`, `discarded`, `approved`, `superseded`, or `removed` (§6.5). |
| `reference_profile_ids` | uuid[] | The confirmed profiles it was inferred from, 1 to 3. |
| `country_pack` | text | The pack the job's `location_country_code` selected when the run started (§6.3); the run's fence (§7.2). |
| `job_criteria_digest` | bytea (32) | SHA-256 of the job's own criteria when inferred (IDs, names, weights), canonical encoding. |
| `proposal` | jsonb, nullable | `[ ProposedCriterion ]` (§6.4). Set on `proposed`. |
| `criteria` | jsonb, nullable | `[ CalibrationCriterion ]`: the submitted ones (§6.6), kept unchanged on `approved`. Set on `submitted`. |
| `share` | integer, nullable | 10 to 100: the share of the target weight the calibration criteria carry (§6.6). Set on `submitted`, kept on `approved`. |
| `submitted_by`, `submitted_at` | uuid, timestamptz, nullable | The user who submitted the current `criteria` and `share` (§7.3). Set on every submission. |
| `submission_digest` | bytea (32), nullable | SHA-256 of the canonical encoding of `criteria`, `share`, and the number of the job's own criteria at submission (§6.6, effective share); the approver names it, so they approve exactly what they read (§7.3). |
| `version` | integer, nullable | The job's `calibration_version` this approval set. |
| `failure_code` | text, nullable | Set on `failed`. |
| `generation` | jsonb, nullable | `{ provider, model, prompt_version, usage_record_ids }`. |
| `created_by`, `created_at` | | The user who ran the inference. |
| `decided_by`, `decided_at` | uuid, timestamptz, nullable | The approving, rejecting, or discarding user. |
| `self_approved` | boolean | True when an `owner` approved their own submission (§7.3). |

### 5.4 `jobs` and ATS-006 additions (CE, S3)

- `jobs.calibration_version` (integer, default 0): 0 means never calibrated. Each approval or removal (§7.3, and the automatic removal of §6.6) adds 1 in the same transaction. ATS-006 hashes it into the explanation input hash (ATS-006 §7.9); it is not a content field and changes in every job status.
- `job_criterion_embeddings` (ATS-006 §5.4) also holds the embeddings of approved calibration criteria, keyed by their `CalibrationCriterionId`.
- `application_fit_evaluations.calibration_version` (integer): the job's `calibration_version` the evaluation used (§6.7).

### 5.5 `calibration_ranking_snapshots` (CE, S3)

The ranking of a job just before an approval, for the diff (§7.4).

| Column | Type | Rules |
| :--- | :--- | :--- |
| `organization_id`, `business_unit_id`, `job_calibration_id`, `application_id` | uuid | Composite foreign keys; primary key `(job_calibration_id, application_id)`. |
| `candidate_id` | uuid | For erasure. |
| `rank` | integer | 1-based, by ATS-006's order (§6.8 there). |
| `fit_raw`, `score_halves` | integer | Copied from the evaluation. |
| `consent_grant_id` | uuid | The evaluation's (ATS-006 §4): the withdrawal purge deletes the row with the evaluation (§7.6). The approval copies an evaluation into the snapshot only when its `consent_grant_id` is the candidate's **active** `ai_scoring` grant, read in the approval transaction (the same rule as ATS-007). A withdrawal can still commit between that read and the approval's commit, so the snapshot's cleanup pass (§7.6) deletes any row whose grant is no longer active. |

## 6. Rules

### 6.1 Reference profile lifecycle (CE, S1; extraction S2)

1. **Upload** (§7.1): the file is checked and its text extracted in memory, the text is anonymized (§6.2), and only then is the row inserted, `awaiting_review`. Nothing is sent to a provider.
2. **Review.** While `awaiting_review`, a user with `jobs.calibrate` reads the anonymized text with every placeholder highlighted, may remove more spans (manual redactions), and confirms. Confirming sets `confirmed`. A confirmed profile is never edited again; to change it, delete it and upload again.
3. **Extraction (S2).** An inference run (§6.4) extracts every confirmed profile that has no extraction yet and sets it `extracted` (or `failed` with a code). Extraction is reused by later runs.
4. **Delete** removes the row and its reference embeddings at once, in any status. An `inferring`, `proposed`, or `submitted` calibration that used it becomes `discarded` in the same transaction. An `approved` calibration keeps its criteria: they hold no text of the profile beyond the criteria names it approved (§6.6).
5. **Outdated anonymization.** A newer build may add list words, and the job may move to a pack that strips institutions, so a stored profile can fail its check when it is read again (B2). **The stored-row check** is the fail-closed pass of §6.2 (rules 3 to 8) plus rule 9 under the job's **current** pack (§6.3): when that pack's `strip_education_institutions` is on, a stored text that still holds an Education section heading or a word of the institution list outside a placeholder fails. So a profile confirmed under a pack that keeps schools becomes `failed` with `anonymization_outdated` once the job's pack strips them. The API then reports it with status `failed` and `failure_code` `anonymization_outdated`, returns no `anonymized_text`, and an inference that would use it fails with that code; the review screen tells the user to delete the profile and upload it again. Nothing of the stored text reaches a provider.
6. **Retention.** When the job becomes `closed` or `filled`, the same transaction deletes its reference profiles (by the rule above), so a profile lives no longer than the job's search.

### 6.2 The anonymization pipeline (CE, S1)

`ats_core::calibration::anonymize(input: &RawReference, terms: &RedactionTerms, pack: &AnonymizationProfile) -> Result<AnonymizedText, AnonymizeError>` is pure and deterministic. It never calls an LLM, never reads the database, and runs before anything is stored. `AnonymizationProfile` is the union of the job's Country Pack's lists and the `generic` baseline, for `en-US` and `pt-BR` both (a reference may be in either language, whatever the job's language).

**Input.** For `pdf` and `docx`, the visible text that ATS-006's extractor returns, page by page, with a DOCX's header and footer parts marked as such (ATS-006 §6.2: hidden text removed, run in its child process with its limits, B1); for `text`, the submitted text. Images in a document are never read: only the text layer is extracted, so a photo never enters the pipeline. JPEG and PNG files are refused (`422 unsupported-file`), because reading them would need OCR by a provider before anonymization. The character rules of ATS-006 §6.2 (control, bidirectional, zero-width, tag characters) apply to every input.

**Rules,** applied in this order. Each removed span is replaced by a placeholder, recorded in `redactions` with its category:

| # | Rule | Placeholder (`category`) |
| :--- | :--- | :--- |
| 1 | **Header block** (every input format): everything before the first line that is a section heading from the committed heading lists ("Experience", "Work experience", "Skills", "Summary", "Profile", "Projects", "Education", and their Portuguese forms) is removed. With no recognized heading, the leading lines are removed up to the first line of more than 8 words, at most the first 5 non-empty lines (a name, a city, and contact lines are short; a prose profile starts with a long line and loses nothing), and the profile gets the warning `no_header_detected`. | `[header]` (`header`) |
| 1b | **Page headers and footers** (`pdf` and `docx`): a DOCX's header and footer parts are removed whole; in a PDF, a line that is the first or the last non-empty line of 2 or more pages (compared after normalization, with digits ignored, so "Jane Doe – page 2" matches "Jane Doe – page 3") is removed wherever it occurs. | `[header]` (`header`) |
| 2 | **Labelled personal fields:** a line that starts with a label from the committed label lists (name, full name, email, phone, mobile, address, date of birth, DOB, born, age, gender, sex, pronouns, nationality, citizenship, place of birth, marital status, photo, LinkedIn, GitHub, website, SSN, ID, passport, driver's license, and their Portuguese forms, such as CPF, RG, CNH, and the words for marital status and birthplace), followed by `:` or a tab: the value up to the end of the line is removed; the label stays. | `[personal]` (`personal`) |
| 3 | **Contact patterns:** email addresses; URLs and `www.` hosts; `@handles`; phone numbers (8 to 15 digits with `+`, spaces, dots, hyphens, or parentheses between them; a run made only of years and months with range separators, such as "2015 – 2019" or "03/2019 - 11/2021", is a date range and stays). | `[contact]` (`contact`) |
| 4 | **Identifiers and addresses:** person tax IDs of every pack (SSN, CPF), with or without punctuation; postal codes of every pack's format (`NNNNN`, `NNNNN-NNNN`, `NNNNN-NNN`, `NNNNNNNN`); a line that contains a postal code and a word of the committed address list (street, avenue, road, suite, apartment, and their abbreviations and Portuguese forms) is removed whole, because it is an address. | `[address]` (`address`) |
| 5 | **Dates with a day** in any order (`03/14/1988`, `14.03.1988`, `1988-03-14`, "March 14, 1988", "14 March 1988", and the Portuguese day-month-year form with the month written out). A month and year ("03/2019", "March 2019") stays: work history needs it. | `[date]` (`date`) |
| 6 | **Age phrases and age proxies:** "{number} years old", "{number} yrs old", "aged {number}", "age {number}", "born in {year}", "born {year}", "year of birth {year}", "class of {year}", "graduated in {year}", "graduated {year}", and their Portuguese forms, using the guardrail's `{number}` placeholder (ADR 0005 §4) and a `{year}` placeholder (four digits, 1900 to the current year). In every pack, every `{year}` inside the Education section (from its heading to the next heading) is also removed, because a graduation year is an age proxy. **Age next to a name:** a list item that is only a number from 10 to 99 (between `,`, `;`, `|`, `/`, a dash, parentheses, or a line end) directly after a `[name]` or `[header]` placeholder, or after another item of that line this rule or rule 7 removed, is removed ("Jane Doe, 34, married" keeps nothing but placeholders). This part runs after rule 8, which creates the `[name]` placeholder. | `[age]` (`age`) |
| 7 | **Gender markers and marital and family status:** honorifics (Mr, Mrs, Ms, Miss, Mx, and their Portuguese forms), gendered pronouns (he, she, him, her, his, hers, himself, herself, and the Portuguese third-person pronouns and their contractions), and the words of the committed gender, marital, and family lists (male, female, man, woman, wife, husband, mother, father, maternity, paternity, pregnant; married, divorced, widowed, widow, widower; children, kids, son, daughter; and their Portuguese forms), plus "{number} children", "{number} kids", and their Portuguese forms as one span. Words that are common in work text ("single", "separated", "engaged", "child", and their Portuguese forms) are removed only when they are a whole list item (between `,`, `;`, `|`, `•`, or a line start or end) or follow a marital-status label, so "single sign-on", "single-page application", "child process", and "engaged stakeholders" stay (kept vectors). | `[person]` (`gender` or `family`) |
| 8 | **Names (redaction terms):** each redaction term (§7.1; required for every profile unless a `model` profile carries the no-real-person attestation), and each of its words of 2 or more letters, wherever it occurs as a whole word, including possessives ("Jane's"); plus each part of 3 or more letters of the local part of a removed email address (split on `.`, `_`, `-`, and digits). **Joined forms:** the term's words joined in their order with nothing, `_`, `.`, or `-` ("janedoe", "jane_doe", "jane.doe", "jane-doe"), and each term word of 4 or more letters, are matched inside any token (a run of characters between spaces), and the whole token is removed: "jane_doe/fastlib", "JaneDoe", "janedoe.dev", and "github.com/janedoe" each become `[name]`. A term word of 2 or 3 letters is matched inside a token only as a whole part of it (parts split on `_`, `.`, `-`, `/`, `@`, digits, and a change from lower to upper case), so "Li" removes "li_wei" and "LiWei" but not "Linux". | `[name]` (`name`) |
| 9 | **Educational institutions,** only when the pack's `strip_education_institutions` is on (§6.3): the Education section (from its heading to the next heading) is replaced as a whole, and every other line that contains a word of the committed institution list (university, college, institute, school, academy, and their Portuguese forms) is removed whole. | `[education]` (`institution`) |

- **Portuguese words** of every rule live only in the committed `pt-BR` list files and their test vectors, never in this spec.
- **Matching** for rules 1, 1b, 2, 6, 7, 8, and 9 uses the guardrail's normalization (job requisitions spec §6.3, ADR 0005 §4): case-insensitive, whole-word, insensitive to diacritics, and with ATS-003 S2b's look-alike folding when it is on `main` (§11.4).
- **The lists** are committed files per language in `crates/ats-core/src/country_packs/generic/anonymization/` (the baseline) and in a pack's own directory where it adds words, each with test vectors: texts whose named span must be removed and texts that must be kept ("he" inside "the", "Mr" inside "Mrs." handled once, "mother" inside "motherboard", "Christian Dior" with no name term, a month-year range, a year range that looks like a phone number, a five-digit count of users, a work-history year outside the Education section, a prose `model` profile whose first line has more than 8 words, "single sign-on" and "child process" with no list context, "Linux" with the term "Li"; and removed: "JaneDoe", "jane_doe/fastlib", "janedoe.dev", "Jane Doe, 34, married, two children"). The loader fails on a list with no vectors (B3).
- **Fail closed.** After the rules, the anonymizer runs rules 3 to 8 again on its own output. Any match is a defect: the upload fails with `422 validation-failed` (`reference_profile.anonymization_incomplete`) and nothing is stored. The second pass is the test oracle, not a second chance.
- **Manual redactions** (§7.1) replace a span of `anonymized_text` with `[redacted]` (`manual`) and produce a new `AnonymizedText`. They may not split a placeholder.
- **Warnings.** `no_header_detected` (rule 1 found no heading and removed the short leading lines) and `no_redaction_terms` (a `model` profile was uploaded without terms under the no-real-person attestation) are shown on the review screen. Neither blocks.
- **Limits, stated in the product.** The pipeline finds personal data by structure and by the words it is given. Employers, cities, and rare job titles are not personal fields and stay in the anonymized text, though together they can point to one person; the reviewer removes them by hand where needed. It cannot recognize a name it was not given that appears outside the header, or gender carried by grammar alone (Portuguese adjective endings, for example). That is why a person must review and confirm the text before any AI reads it (P2), and why the uploader must give the person's name for an `internal` profile (§7.1).

### 6.3 Country Pack setting (CE, S1)

`CountryPack::anonymization(country) -> AnonymizationProfile { strip_education_institutions: bool, … }`.

| Pack | `strip_education_institutions` | Why |
| :--- | :--- | :--- |
| `us` | on | School names are a known proxy for race and socioeconomic background, a disparate impact risk under Title VII. |
| `eu` | on | Data minimisation (GDPR art. 5(1)(c)) and the bias examination the AI Act requires of high-risk recruitment systems (art. 10(2)(f)). |
| `br` | on | Lei 9.029/1995 forbids discriminatory practices in hiring; school prestige is a proxy for social origin. |
| `generic` | off | No rule basis; a pack adds it where its law calls for it. |

The value follows the job's pack (from `location_country_code`). Rules 1 to 7 (with 1b) apply in every pack, and rule 8 whenever terms exist or a removed email address gives it words.

**A change of the job's pack.** A job write that changes the pack its `location_country_code` selects does, in the same transaction and under the job row lock of that write: every `inferring`, `proposed`, or `submitted` calibration of the job becomes `discarded` (`audit_logs` `job.calibration_discarded` with `reason: "job_pack_changed"`, the same way a criteria change removes an approved one in §6.6), and the stored extractions and reference embeddings of the job's profiles are deleted, so the next inference extracts them again under the new pack (§6.4). The profiles themselves stay; the stored-row check (§6.1 item 5) decides whether each is still usable. **The approved calibration** is re-checked in the same transaction: the institution drop of §6.4 step 5 and `JobGuardrail::check` (built as §6.4 step 6) run on its `criteria` with the new pack. If any criterion matches an institution word where the new pack strips institutions, or gets a `block` finding, the calibration is removed exactly as §6.6 removes one: status `removed`, `calibration_version + 1`, `audit_logs` `job.calibration_removed` with `reason: "job_pack_changed"`, and the re-score of §6.7. Otherwise it stays. Approval itself re-checks with the pack it reads under the job row lock (§7.3), and the pack change takes the same row lock, so one of them sees the other's result. **Tests (S3):** a profile confirmed while the job is in `generic`, then the job moves to `us`: the profile reads `failed` with `anonymization_outdated`, no `anonymized_text` is returned, and an inference that would use it fails with that code and sends nothing to the provider; a calibration `submitted` in `generic`, then the job moves to `us`: the calibration is `discarded`, the audit row carries `job_pack_changed`, and an approve with its digest gets `409 conflict`; an `approved` calibration with a criterion naming an institution, then the job moves from `generic` to `us`: the calibration is `removed` with `job_pack_changed`, `calibration_version` grows by 1, and the job is re-scored on its own criteria; the same with criteria that pass the new pack keeps the calibration; an approval that commits just before the pack change (barriers, no `sleep`): the pack change finds it `approved`, re-checks it, and removes it; a write that keeps the pack changes nothing.

### 6.4 Extraction and the proposal (CE, S2)

**Per reference profile** (`calibration.extract`): `LlmGateway::complete` with the anonymized text as one untrusted input with the gateway label `reference_profile`, built from `AnonymizedText` (§4). The instructions ask for the skills with their time windows, the positions' titles with their windows, and at most 5 implicit domain criteria (areas of knowledge the work shows, such as "payment systems"), in the job's language, and forbid any statement about the person. The output schema:

```text
Extraction = {
  skills:    [ { name, windows: [ { start, end } ] } ],   // 0 to 60
  positions: [ { title, start, end } ],                   // 0 to 20
  domains:   [ { name, description } ]                    // 0 to 5
}
// stored with the server's count of dropped items:
StoredExtraction = Extraction + { dropped_personal_count }
```

Months as in ATS-006 §6.4 (`YYYY-MM`, `end` null means current), normalized by the same server rules, with the upload's date as the reference date. There is no name, school, employer, or location member, so the schema cannot carry them. **Output limits and checks:** the job criteria limits apply to the output (a skill or domain `name` and a position `title` 1 to 120 characters, a domain `description` at most 500); an answer over a limit is `invalid_extraction` after the gateway's repair. Rules 3 to 7 of §6.2, and rule 9 when the job's pack strips institutions (§6.3), then run on every `name`, `title`, and `description`, and an item with a match is dropped before the extraction is stored or embedded (counted in the extraction's `dropped_personal_count`), so no contact detail, identifier, date with a day, age phrase, gender marker, or (in such a pack) institution the provider wrote can reach the stored extraction, the reference embeddings, the proposal, a prompt, or the AI audit `weights`. Rule 8 is not replayed on the output: the redaction terms are never stored (B1), and the provider reads only the anonymized text; the human review (P2) is the control for names. Then the skill and domain names are embedded with `embed` (purpose `calibration.embed`) into the reference embeddings (§5.2). Failure codes: `invalid_extraction`, `ai_not_configured`, `capability_unsupported` (no embeddings), `provider_error`, and `anonymization_outdated` (§6.1 item 5).

**Per job** (the proposal), computed by `ats_core::calibration::propose` from the extractions and embeddings only, with no further AI call:

1. **Candidate criteria** are the skill and domain names of every extraction, normalized (ATS-006 §6.6), duplicates merged. Each is embedded with `embed` (purpose `calibration.embed`; job data, not personal data).
2. **Support:** for each candidate criterion `k` and reference `r`, `k` is supported by `r` when `max over r's items i of sim(k, i) >= SUPPORT_MIN_SIMILARITY` (700 per mille), with `sim` exactly as ATS-006 §6.7 step 1. `support(k)` is the number of references that support it.
3. **Recency:** `months_since_used(k)` = the smallest, over the supporting references' matching skills, of the whole months from the window's end (or the upload date for a current window) to the upload date; null for a domain.
4. **Already covered:** a candidate criterion whose normalized name equals the name of one of the job's own criteria, or whose `sim` to one of them is 1000, is not proposed; it is listed in `covered` with that criterion's ID.
5. **Institutions:** when the pack strips institutions, a candidate criterion that contains a word of the institution list is dropped and counted in `dropped_institution_count`.
6. **Guardrail:** each remaining name and description runs through `JobGuardrail::check` of the job's pack and language as if it were a criterion of the job (job requisitions spec §6.3): the check gets a `JobContent` that is the job's current content with `requirements.criteria` replaced by the candidate criteria, in order (each with its name, its description, or an empty description for a skill), and only the findings whose pointer is `/requirements_json/criteria/{index}/…` are kept and given to the criterion at that index. Findings on the job's own fields (title, description, pay, location) are not a calibration's concern and are dropped. A `block` finding marks it `blocked`; a `warn` finding is shown.
7. **Order and cut:** support descending, then `months_since_used` ascending (nulls last), then normalized name; the first 10 (`MAX_CALIBRATION_CRITERIA`).
8. **Defaults:** `selected` is true when `2 * support > m` for `m` references (a strict majority: 1 of 1, 2 of 2, 2 or 3 of 3; never 1 of 2) and the criterion is not `blocked`; the default weights are the support counts of the selected ones, normalized with `normalize_weights`.

`ProposedCriterion = { id, name, description, kind: "skill" | "domain", support, reference_count, months_since_used, findings: [ ComplianceFinding ], blocked, selected, default_weight }`.

**Determinism.** For the same extractions and embeddings, `propose` returns byte-identical proposals whatever the order of references, items, and criteria (proptest, S2).

### 6.5 Calibration lifecycle (CE, S2 and S3)

| From | Action | To |
| :--- | :--- | :--- |
| — | infer (§7.2) | `inferring` |
| `inferring` | the job succeeded / failed | `proposed` / `failed` |
| `proposed` | submit (§7.3, `jobs.calibrate`) | `submitted` |
| `submitted` | submit again, by anyone with `jobs.calibrate` (they become the submitter) | `submitted` |
| `submitted` | reject (§7.3, `jobs.approve`) | `proposed`; the submission is cleared |
| `submitted` | approve (§7.3, `jobs.approve`, not the submitter) | `approved`; the job's earlier `approved` row becomes `superseded` |
| `inferring`, `proposed`, `submitted` | discard, a new inference, a used profile deleted, a change of the job's pack (§6.3), or (for `inferring`) the run's pack fence (§7.2) | `discarded` |
| `approved` | remove (§7.3), the job's own criteria go from none to some or from some to none (§6.6), or a pack change its criteria fail (§6.3) | `removed` |

Submitting changes no score; only an approval does (§6.7).

Every change is a conditional update of the current status, so of two concurrent approvals exactly one succeeds and the other gets `409 conflict` (test).

### 6.6 Target criteria (CE, S3)

The **target criteria** of a job are the criteria the match score uses: the job's own criteria (`requirements_json`) and the criteria of its `approved` calibration, if any. Together with their embeddings they are the job's **target vector**.

- A `CalibrationCriterion` is `{ id, name, description, kind, weight }`, with `weight` an integer from 1 to 100, the calibration criteria's weights summing to 100. Calibration criteria are never `must_have`.
- **Weights.** With the calibration `share` `S` (10 to 90 when the job has its own criteria; 100 when it has none), the inputs are `(100 − S) × w(c)` for each job criterion and `S × w(k)` for each calibration criterion, and the target weights are `normalize_weights` of those inputs, in that order (job criteria first). `normalize_weights` (job requisitions spec §5.3) is extended to accept 1 to 30 inputs; its properties and examples are unchanged (S3 extends its proptest).
- **The target criteria are derived, never stored.** `ats_core::calibration::target_criteria(&Job, Option<&JobCalibration>) -> Vec<TargetCriterion>` computes them on every read, so a later edit of the job's own criteria (in `draft`) takes effect with the calibration still applied. `TargetCriterion = { id, name, description, weight, must_have, source: "job" | "calibration" }`.
- **Effective share.** `normalize_weights` gives every input at least 1, so the weight the calibration criteria really carry can differ from `share`: with 20 job criteria, a `share` of 90 gives the calibration at most 80. The **effective share** is the sum of the calibration criteria's target weights, and the **effective weights** are their target weights, both from `target_criteria` against the job's criteria. `JobCalibration` carries `effective_share` and `effective_weights: [ { id, weight } ]` for a `submitted` or `approved` row (with the same visibility as `share`), computed on read, and the approval screen shows them next to `share`. `submission_digest` also binds the number of the job's own criteria at submission, so a submission whose effective share changed because the job gained or lost a criterion gets `409 calibration.submission_changed` on approve. **Tests (S3):** 20 job criteria and `share: 90` give an effective share of at most 80, reported as such; 1 job criterion, 10 calibration criteria, and `share: 10` give an effective share of at least 10; `share: 100` on a job with no criteria gives exactly 100; a job criterion added after submission changes the digest.
- **The share follows the job's criteria.** `share` is 100 only for a job with no criteria of its own, and 10 to 90 only for a job with some. So a write that changes the job's own criteria from none to some, or from some to none, removes the job's `approved` calibration in the same transaction: status `removed`, `calibration_version + 1`, `audit_logs` `job.calibration_removed` with `reason: "job_criteria_changed"`, and the re-score of §6.7, exactly as a removal by a user. A `submitted` or `proposed` calibration is left as it is and fails its approval with `calibration.stale` (the criteria digest changed). Without this rule, a calibration approved with `share: 100` would leave each new job criterion an input of 0, which `normalize_weights` raises to a weight of 1, and the requisition's approver would see weights the score does not use. `target_criteria` also refuses (an internal error, never a score) a calibration whose `share` does not fit the job's criteria (tests: a job with `share: 100` gains a criterion and its calibration is `removed` and the job re-scored on its own criteria; a job with `share: 40` loses its last criterion and the same happens; an edit that keeps criteria present keeps the calibration).
- Without an approved calibration, the target criteria are exactly the job's criteria with their weights, so every score of ATS-006 is unchanged (test: byte-identical evaluations before and after S3 for an uncalibrated job).

### 6.7 Effects of an approval (CE, S3)

ATS-006 reads the target criteria wherever it reads "the job's criteria":

- **Score:** `evaluate_application_fit_job` and `rescore_job_fit` compute ATS-006 §6.7 over the target criteria with their target weights. The criteria digest the commit re-checks (ATS-006 §7.6 step 2) is taken over the target criteria and `calibration_version`, so an evaluation that read the old target never stores (the existing re-check, extended). The evaluation stores `calibration_version`. **No free text in the chain:** its AI audit row's chained `weights` (ADR 0004 §4 and §5) record a calibration criterion only as `criterion_id`, `source`, its target weight, and `calibration_version`, never its name or description, because a provider wrote those and the chained row is never erased; the calibration criteria's names and descriptions go into the entry's erasable payload (`ai_audit_payloads`, ADR 0004 §5). The job's own criteria stay as ATS-006 A6 records them (B6).
- **Explanations:** `explain_application_fit_job` sends the target criteria in its `job_requirements` input (names, descriptions, and for calibration criteria the line "inferred from reference profiles"), never a reference profile's text. The input hash includes `calibration_version` (ATS-006 §7.9), so every explanation of the job is stale at once and is never served again; the next evaluation generates a new one.
- **Re-ranking:** the approval transaction snapshots the job's current ranking (§5.5), sets the job's `calibration_version`, stores the calibration criteria's embeddings (computed by the inference run, §6.4), and enqueues `evaluate_application_fit_job` for every application of the job that has a scoring parse. No provider call is needed for a candidate: the candidates' skill embeddings are stored, and only similarities are recomputed. Each evaluation runs ATS-006's consent guard as before.
- **Removal** sets `calibration_version + 1` and re-scores the same way with the job's own criteria; it takes no snapshot.

### 6.8 Ranking diff (CE, S3)

For the job's current `approved` calibration: `before` is its snapshot; `after` is the job's current ranking (ATS-006 §6.8 order). An application is `pending` while it has a scoring parse, its candidate's consent is active, and its evaluation's `calibration_version` is not the job's. **Consent, by grant equality.** Both sides use the same rule: a `before` row is read only when its `consent_grant_id` is the candidate's active `ai_scoring` grant, and an `after` row only when its evaluation's `consent_grant_id` is that grant. A candidate with no active grant, or whose active grant is not the one a row was computed under (a withdrawal then a re-grant, before the purge ran), has no row on that side; an application with neither side is omitted. So a score computed under a withdrawn grant is never shown, as `before` or as `after`. The diff is deterministic: the same snapshot and evaluations give the same diff (test).

### 6.9 The canary property test (CE, S1 and S3)

The epic's gate: **zero canary tokens reach embeddings, target vectors, or LLM explainability prompts.**

- **Generator.** Arbitrary reference profiles built from a structure: a header (name, email, phone, street address with a postal code of a random pack, date of birth, photo caption), labelled personal fields, a body of sections with sentences that repeat the first name, the surname, a possessive, and the name in upper case and without accents, pronouns and honorifics, an age phrase, and, for a pack with `strip_education_institutions` on, an Education section and a body line naming an institution. Every personal value contains a **canary**: a random token from a reserved alphabet that occurs nowhere else (for digits, a random digit sequence in a format of rule 3, 4, or 5). Line breaks, extra spaces, and case vary. **Every digit fragment of 3 or more digits** inside a personal value is registered as a canary of its own, so a partly removed phone number or postal code is still caught. The name is given as a redaction term, as the upload requires. **Generator cases also include:** a `model` profile with no terms and the no-real-person attestation, whose personal values sit only where the structure rules apply (the header lines, labelled fields, contact patterns, dates, age phrases); a `text` profile with a header block before the first heading and one with no heading at all; a `pdf`-shaped input (extractor output page by page) and a `docx`-shaped input (with header and footer parts) whose page header and footer repeat the name and contact details on every page; an unlabelled birth year in the body ("Born in 1988", "Class of 2010", a year on an Education line); **the name in joined forms** inside tokens (a handle, a repository path such as "jane_doe/fastlib", a CamelCase form, a domain such as "janedoe.dev", each with the canary in every part); and **marital and family status** in the header and the body (a marital word as a list item, "{number} children", and an age as a bare number right after the name, as in "Jane Doe, 34, married, two children"). For the bare age, which is too short to be a canary, the assertion is structural: no number list item follows a `[name]` or `[header]` placeholder in the output, and no word of the rule 7 lists remains outside the kept contexts.
- **S1 (the pipeline):** for every generated profile, as `text`, and for committed PDF and DOCX fixtures holding canaries in the header, the body, the document properties, and a photo's alternative text: `anonymize` succeeds, and its output contains no canary (compared after the guardrail's normalization), no gendered word of the lists, no date with a day, no age phrase or proxy of rule 6, and no pattern of rules 3 and 4.
- **S3 (the whole path):** through the HTTP API, with an **echoing fake provider** installed for `calibration.extract` in the test only, which carries every word of its untrusted input into skill names and domain descriptions while honouring the extraction schema's limits (words spread over up to 60 skills of at most 120 characters and 5 domains of at most 500; the S3 generator keeps the anonymized text short enough that every word fits), and which also invents one skill name of its own holding a fresh canary (a name the provider writes itself, in no input), so any leaked token would travel on: upload, confirm, infer, approve every proposed criterion that is not `blocked`, re-score the job's applications, and generate their explanations. The test records every provider request and asserts that no canary occurs in: any `embed` input (reference embeddings and the target vector), any completion's instructions or untrusted inputs (extraction and `fit.explain`), `job_reference_profiles.extraction`, `job_calibrations.proposal`, `criteria`, and `generation`, the AI audit `weights` (`ai_scoring_audit_logs`; the provider-written canary included, since a calibration criterion's name never enters the chain), `audit_logs`, `job_reference_profiles.label`, every API response body the test receives, captured logs, and job payloads. Comparison uses the guardrail's normalization, as in S1.
- Both run with at least 256 cases in CI; the S3 test may use fewer cases over HTTP (at least 32) because it is end to end, and runs the 256 at the level of `anonymize` plus `propose`.

## 7. Contracts

### 7.1 Reference profiles (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/reference-profiles` | `jobs.calibrate` (users only) | `multipart/form-data`: `profile` JSON `{ kind, redaction_terms, attested, no_real_person?, text? }` (an unknown member, `label` included, is `422`) and, unless `text` is given, `file` | `201 ReferenceProfile` | `409 conflict` (`reference_profile.limit`: 3 already), `409 job-state-conflict` (job `closed` or `filled`), `413`, `422 unsupported-file`, `422 validation-failed` |
| `GET …/reference-profiles` | `jobs.calibrate` | — | `200 { items: [ ReferenceProfileSummary ] }` | `404` |
| `GET …/reference-profiles/{id}` | `jobs.calibrate` | — | `200 ReferenceProfile` | `404` |
| `POST …/reference-profiles/{id}/redactions` | `jobs.calibrate` (users only) | `{ start, end }` | `200 ReferenceProfile` | `409 conflict` (not `awaiting_review`), `422` (`redaction.out_of_range`, `redaction.splits_placeholder`) |
| `POST …/reference-profiles/{id}/confirm` | `jobs.calibrate` (users only) | — | `200 ReferenceProfile` | `409 conflict` (not `awaiting_review`) |
| `DELETE …/reference-profiles/{id}` | `jobs.calibrate` (users only) | — | `204` | `404` |

- **The upload.** `file`: PDF or DOCX by magic bytes, at most 10 MiB (11 MiB route limit), extracted by ATS-006's extractor with its limits (B1). `text`: 1 to 50,000 characters. `kind`: `internal` or `model`. `redaction_terms`: 0 to 10 strings of 2 to 100 characters, the person's name and any other word to remove; **at least one for every profile** (`422`, `reference_profile.name_required`), except a `model` profile with `no_real_person: true`. That attestation states the profile was written for the job and describes no real person; it is refused on `internal` (`422`, `reference_profile.no_real_person_invalid`). It is stored (`no_real_person_attested`), recorded in `audit_logs`, shown on the review screen with the warning `no_redaction_terms`, and it changes only one thing: rule 8 has no terms to apply. Every other rule and the review step stay. `attested` must be `true` (`422`, `reference_profile.attestation_required`): the uploader confirms that the organization may use this profile to calibrate the job and that it will be anonymized before any AI processing. The server sets `label` (§5.1). An anonymized text over 50,000 characters gets `422` (`reference_profile.too_long`).
- **What is stored**: the row of §5.1, nothing else. The response carries the anonymized text, so the uploader reviews it at once.
- `ReferenceProfileSummary = { id, kind, label, input_format, status, warning_codes, redaction_counts: { category: count }, failure_code, created_at, confirmed_at }`; `ReferenceProfile` adds `anonymized_text`, `redactions`, and `anonymizer_version`.
- `audit_logs` (subject `{ kind: "job", id }`): `job.reference_profile_added` (`reference_profile_id`, `kind`, `input_format`, `redaction_counts`, `anonymizer_version`, `attested: true`, `no_real_person`), `job.reference_profile_redacted` (the count), `job.reference_profile_confirmed`, `job.reference_profile_deleted`. Never a label, a term, or any text.
- **The epic's shared schemas** (`ReferenceProfile`, `ReferenceProfileSummary`, `JobCalibration`, `ProposedCriterion`, `CalibrationCriterion`, `TargetCriterion`, `RankingDiff`) are added to `openapi/openapi.json` by S1 as components, so S4 and S5 build against their final types; S2 and S3 attach them to operations without changing them.

### 7.2 Inference (CE, S2)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/calibrations` | `jobs.calibrate` (users only) | — | `202 JobCalibration` (`inferring`) | `409 conflict` (`calibration.no_confirmed_profile`, or one `inferring`), `409 ai-not-configured`, `409 job-state-conflict` (`closed`, `filled`) |
| `GET …/calibrations` | `jobs.read` | — | `200 { items: [ JobCalibration ] }`, newest first | `404` |
| `GET …/calibrations/{id}` | `jobs.read` | — | `200 JobCalibration` | `404` |
| `POST …/calibrations/{id}/discard` | `jobs.calibrate` (users only) | — | `200 JobCalibration` | `409 conflict` (not `proposed`) |

- **Infer** uses every `confirmed`, `extracted`, or `failed` profile of the job (1 to 3; a failed extraction is tried again), discards an existing `proposed` row in the same transaction, and enqueues `infer_job_calibration_job` (calibration ID), storing the job's current pack in `country_pack`. **The pack fence.** Before each provider call (`complete` or `embed`), the run re-reads the job's pack under the job row `FOR SHARE` and compares it with `country_pack`; and every write of the run (an extraction, the reference embeddings, the proposal) happens in a transaction that first takes the job row `FOR SHARE` and makes the same comparison. On a mismatch, or when the calibration is no longer `inferring`, the run sets nothing but `discarded` (if still `inferring`), makes no further call, and writes no extraction, embedding, or proposal, so nothing extracted under one pack is stored under another. A pack change (§6.3) takes the job row for update, so it waits for a running fenced write or runs before it. The fence takes no candidate or application lock (ADR 0008 §3). **Tests (S2):** a pack change between the run's start and its first dispatch: the run is `discarded` and the fake provider records no call; a pack change between the provider's answer and the extraction write (barriers, no `sleep`): the profile has no stored extraction, no reference embedding exists, and the calibration is `discarded`. The job extracts each profile still `confirmed` (§6.4), embeds, and, in its committing transaction, re-checks that every profile it used still exists and that the job's criteria digest is the one it read, then stores the proposal and sets `proposed`; on a mismatch it sets `discarded`. A profile that fails extraction fails the run (`failed`, with the profile's code).
- `JobCalibration = { id, status, reference_profile_ids: [ id ], reference_profile_count, proposal: { criteria: [ ProposedCriterion ], covered: [ { name, criterion_id } ], dropped_institution_count } | null, criteria, share, effective_share, effective_weights, version, failure_code, generation, submitted_by, submitted_at, submission_digest, created_by, created_at, decided_by, decided_at, self_approved }`. Names and descriptions are the job's language. **`proposal` is returned only to a caller with `jobs.calibrate`, `jobs.manage`, or `jobs.approve`**; every other `jobs.read` reader (an `interviewer`, a `client_reviewer`) gets `proposal: null`, and `criteria`, `share`, `effective_share`, `effective_weights`, and `submission_digest` only on a row that was approved (`approved`, `superseded`, `removed`), never on a `submitted` one (test). A calibration carries no reference profile label, kind, or text: labels are read only through `GET …/reference-profiles` (`jobs.calibrate`), and the UI joins them by ID for those users (test: an `interviewer` reads a calibration and its response holds no label).
- `audit_logs`: `job.calibration_inferred` (`job_calibration_id`, `outcome`, `provider`, `model`, `prompt_version`, `usage_record_ids`, counts, finding rule IDs), `job.calibration_discarded`.

### 7.3 Approval and removal (CE, S3)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/calibrations/{id}/submit` | `jobs.calibrate` (users only) | `{ share, criteria: [ { id, weight } ] }` | `200 JobCalibration` (`submitted`) | `409 conflict` (not `proposed` or `submitted`), `409 job-state-conflict` (`closed`, `filled`), `422` |
| `POST …/calibrations/{id}/approve` | `jobs.approve` (users only) | `{ submission_digest }` | `200 JobCalibration` (`approved`) | `403 self-approval-not-allowed`, `409 conflict` (not `submitted`, `calibration.submission_changed`, or `calibration.stale`), `409 job-state-conflict` (`closed`, `filled`), `422` |
| `POST …/calibrations/{id}/reject` | `jobs.approve` (users only) | `{ submission_digest }` | `200 JobCalibration` (`proposed`) | `409 conflict` (not `submitted`, or `calibration.submission_changed`) |
| `POST …/calibration/remove` | `jobs.manage` (users only) | — | `200` the job | `409 conflict` (no `approved` calibration) |
| `GET …/calibrations/{id}/ranking-diff` | `applications.read` | `?cursor&limit` (max 100, default 50) | `200 RankingDiff` | `404`, `409 conflict` (`calibration.not_current`) |

- **Submit and approve are two people's acts (job requisitions spec §7.4, Q1), in every job status.** A user with `jobs.calibrate` submits the selection, the weights, and the share; that user is the submitter (`submitted_by`). A different user with `jobs.approve` then approves or rejects exactly that submission: the request names its `submission_digest`, and a digest that is no longer the row's (a new submission came in) gets `409 conflict` (`calibration.submission_changed`), so nobody approves something they did not read. The approver changes nothing: an approver who wants another selection, weight, or share submits it (they need `jobs.calibrate`, which every role with `jobs.approve` holds), becomes the submitter, and a different person must approve. An approver who is the current submitter gets `403 self-approval-not-allowed`, except an organization `owner`, whose approval of their own submission is recorded with `self_approved: true` on the calibration and in `audit_logs`, so a one-person organization is never stuck. Who ran the inference does not matter; who submitted does. A `recruiter` can infer and submit but never approve (`403 forbidden`). The rule is the same for a `draft` job.
- **Submit** validates: 1 to 10 criteria, each the ID of a proposed criterion that is not `blocked` (`422`, `calibration.criterion_blocked` or `calibration.criterion_unknown`); weights 1 to 100 summing to 100 (`422`, `calibration.weights_sum`; the UI offers "Normalize to 100"); `share` 10 to 90 when the job has its own criteria, exactly 100 when it has none (`422`, `calibration.share_range`). It stores `criteria`, `share`, `submitted_by`, `submitted_at`, and `submission_digest`, with a conditional update of the status, and changes no score.
- **Approve** re-runs the guardrail on the submitted criteria with the current rules (a newer build may block more: `422 calibration.criterion_blocked`, and the submitter must submit again), re-runs the institution drop of §6.4 step 5 with the job's **current** pack (a submitted criterion that contains a word of the institution list where that pack strips institutions gets `422 calibration.criterion_blocked`, and the submitter must submit again), and re-checks `share` against the job's criteria now. Then, under a lock on the job row: the job's criteria digest and the used profiles are still the ones of the proposal, else `409 conflict` (`calibration.stale`); the earlier `approved` row becomes `superseded`; the effects of §6.7 run in the same transaction. The job row lock is `FOR NO KEY UPDATE`, and the approval takes no explicit candidate or application lock, so it keeps ADR 0008 §3's lock order (nothing locks a candidate or an application while holding the job row; the snapshot inserts take only the implicit key-share locks of their foreign keys). The ATS-020 ADR confirms the order (B5).
- **Reject** returns the calibration to `proposed` and clears the submission; it changes no score, so the submitter may reject their own submission (to withdraw it).
- **Removal is limited to what Q1 allows, so one person may do it.** It returns the job to its own criteria, which the requisition's approval (by a second person, job requisitions spec §7.4) already approved, and it adds nothing a second person has not seen; in `draft`, the job's own criteria still wait for that approval. It needs `jobs.manage` and a user principal, and is recorded in `audit_logs` with `reason: "user"`.
- **Tests (S3):** the submitter, a `hiring_manager`, gets `403 self-approval-not-allowed` on approve; a second `hiring_manager` approves; an approver who submits a changed selection becomes the submitter and then gets `403` on approve, and a third user approves; an approve or reject with an old `submission_digest` gets `409 calibration.submission_changed`; an owner approves their own submission and `self_approved` is recorded; a `recruiter` gets `403 forbidden` on approve and reject; the creator of the inference may approve a submission another user made; in a `us` job, a submitted criterion that contains a word the institution list gained after the submission (a test list) gets `422 calibration.criterion_blocked` on approve; a pack change racing an approval (interleaving test with barriers) either discards the calibration first, so the approval gets `409 conflict`, or commits after the approval, which re-checked with the pack it read under the job row lock; reject returns `proposed`; each in `draft` and in `open`; submitting changes no evaluation.
- The job response gains `calibration: { version, calibration_id, share, criteria: [ CalibrationCriterion ] } | null` and `target_criteria: [ TargetCriterion ]`.
- `RankingDiff = { calibration_id, status: "pending" | "ready", pending_count, items: [ { application_id, candidate, stage_id, before: { rank, score } | null, after: { rank, score, fit_status } | null, rank_change, explanation_status } ], next_cursor }`, ordered by `after.rank` (rows without `after` last, by `before.rank`). `candidate` passes through `PiiMasker`, as on ATS-006's ranking. `explanation_status` is `current`, `pending`, or `none` (ATS-006 §7.9).
- ATS-006's `FitEvaluation.criteria[]` and the explanation's items gain `source: "job" | "calibration"`; `FitEvaluation` gains `calibration_version`.
- `audit_logs`: `job.calibration_submitted` (`job_calibration_id`, criterion IDs and weights, `share`, `submission_digest`), `job.calibration_approved` (`job_calibration_id`, `version`, `submitted_by`, criterion IDs and weights, `share`, the superseded ID, finding rule IDs, `self_approved`), `job.calibration_rejected` (`job_calibration_id`, `submission_digest`), `job.calibration_removed` (`reason`: `user`, `job_criteria_changed`, or `job_pack_changed`), and `job.calibration_discarded` (`job_calibration_id`, `reason`: `job_pack_changed`).

### 7.4 Permissions (amends the multi-tenant spec §6.2)

| Permission | Scope | Granted to |
| :--- | :--- | :--- |
| `jobs.calibrate` | unit | **new:** owner, admin, recruiter, hiring_manager; users only, never an API key, because the upload carries a person's attestation. Attaches, reviews, confirms, and deletes reference profiles, runs and discards an inference, and submits a calibration for approval. |

Approving or rejecting a calibration needs `jobs.approve` (owner, admin, hiring_manager; ATS-003 S3) and a user principal, and approving needs a person other than the submitter (§7.3); removing one, which returns the job to its own approved criteria, needs `jobs.manage` and a user principal. An API key gets `403 forbidden` on both, so a person always approves what changes a score. S1 adds `jobs.calibrate` to the role matrix in `ats-core`, the multi-tenant spec's §6.2 table, `GET /v1/roles`, and its snapshot. A `client_reviewer` (EE) and an `interviewer` read calibrations through `jobs.read`, never see a reference profile or a proposal, and see only approved criteria.

### 7.5 Fake provider (CE, S2)

`calibration.extract` reads the anonymized text in the committed fixture format of ATS-006 A9 (`Skill: <name> (<YYYY-MM> – <YYYY-MM or present>)` lines), plus `Domain: <name>` lines, and returns them as the extraction. Documented with the fixtures the E2E suites use.

### 7.6 Erasure and withdrawal (CE, S3)

- **Withdrawal** of a candidate's `ai_scoring` consent: ATS-006's `purge_ai_derived_data` also deletes that candidate's `calibration_ranking_snapshots` rows whose `consent_grant_id` is not the active grant (the same rule as the evaluations, ATS-006 §7.11).
- **The snapshot cleanup pass (one protocol for the race with withdrawal).** The approval takes no candidate lock (§7.3). Instead, in its transaction, it enqueues `purge_calibration_snapshot_job` (calibration ID), which runs only after the approval commits and deletes every row of that snapshot whose `consent_grant_id` is not the candidate's active `ai_scoring` grant (or whose candidate has none). So when a withdrawal and its purge finish before the snapshot rows are committed, the pass removes what the purge could not yet see. It is idempotent and retried like any job. Until it runs, the diff's grant equality (§6.8) already hides such a row.
- **Erasure** (ATS-002 S7): a provider of the candidate data registry deletes the candidate's snapshot rows.
- Reference profiles are not candidate data and are not in the registry: they are deleted by §6.1 items 4 and 6.

## 8. Edition split

| Requirement | Edition | Crate |
| :--- | :--- | :--- |
| Reference profiles, anonymization, extraction, proposal, approval, target criteria, ranking diff, every page | CE | `ats-core`, `ats-api`, `ats-workers`, `frontend/` |
| Masked candidates in the ranking diff for `client_reviewer` | EE (the `PiiMasker` of ATS-001) | `ats-ee` |

The edition parity transcript (multi-tenant spec §9.3) gains the operations of §7 for non-external-client users in the slices that add them.

## 9. Slices and acceptance criteria

Each slice is one ticket and one pull request. Order: **S1 → S2 → S3**, **S1 → S4**, **(S3, S4) → S5**. Backend engineers take S1 to S3; the frontend engineer takes S4 as soon as S1 is merged, and S5 last. Every backend slice regenerates `openapi/openapi.json` and `frontend/src/lib/api-types.gen.ts` and passes the full gate, existing E2E suite included.

| Slice | Depends on | Waits for |
| :--- | :--- | :--- |
| S1 Reference profiles and the anonymization pipeline (the API contract) | ATS-006 S1 (the extractor and its child process, A1) | ADR: B1, B2, B3 |
| S2 Extraction, reference embeddings, and the proposal | S1, ATS-006 S3 (`vector` storage, `sim`), ATS-003 S4 (the fake provider in the API) | ADR: B7 |
| S3 Approval, target criteria, re-ranking, and the ranking diff | S2, ATS-006 S4 (explanations and the input hash) | ADR: B4, B5, B6 |
| S4 Reference profiles on the job page (frontend) | S1 | — |
| S5 The approval screen, the ranking diff, and the epic's journey (frontend) | S3, S4, ATS-006 S5 (the matches page), ATS-006 S6 (the explanation panel) | — |

S1 changes authorization (a new permission), so it carries only the reference profile routes and the pipeline; S2 and S3 split the AI and scoring halves so each can be reviewed on its own.

### Files and tables shared with epics in flight

So engineers on different epics can work at the same time, each slice lists what it shares with ATS-003 S2b, S3, S4, S6, S7, ATS-004 S1 to S5, ATS-005 S1 to S5, ATS-006 S1 to S6, and the ATS-007 spec. Rebase before the gate when one of them has merged.

| Slice | Shared |
| :--- | :--- |
| S1 | Tables: `jobs` (foreign key only), `audit_logs` (new actions). Files: the role matrix and its snapshot (`crates/ats-core/src/auth/permissions.rs`; ATS-003 S3 adds `jobs.approve` there), `GET /v1/roles`, the multi-tenant spec §6.2 table, ATS-006's extractor and child process (`crates/ats-core/src/resumes/`, ATS-006 S1), the Country Pack files (`crates/ats-core/src/country_packs/`; ATS-003 S2b, ATS-006 S2 postal rules), the guardrail's matcher (`crates/ats-core/src/country_packs/job_rules*`; ATS-003 S2b), the `AuditEvent` enum, the cross-tenant proptest harness, the parity transcript (`crates/ats-diff-oracle/`, a `CODEOWNERS` path), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S2 | Tables: `job_calibrations`, `reference_skill_embeddings` (new). Files: the LLM gateway and fake provider (`crates/ats-core/src/ai/`; ATS-003 S4, ATS-005 S1, ATS-006 S1 to S4), ATS-006's similarity code (`crates/ats-core/src/fit/`, ATS-006 S3), `crates/ats-workers/src/lib.rs` (ATS-004 S2, ATS-005 S2, ATS-006 S1 to S4), `openapi/openapi.json`, the generated types, a new file in `migrations/`. |
| S3 | Tables: `jobs` (`calibration_version`), `job_criterion_embeddings`, `application_fit_evaluations` (ATS-006 S3), `ai_scoring_audit_logs` and its `weights` encoding (ATS-006 A6; append-only, a `CODEOWNERS`-reviewed change), `calibration_ranking_snapshots` (new). Files: `normalize_weights` (`crates/ats-core/src/jobs/`; ATS-003), ATS-006's evaluation, re-score, explanation, and purge jobs (`crates/ats-core/src/fit/`, `crates/ats-workers/`), the job status transitions (`crates/ats-core/src/jobs/`; ATS-003 S3, for §6.1 item 5), the candidate data registry (`crates/ats-core/src/privacy/registry.rs`; ATS-002 S7, ATS-004, ATS-005, ATS-006), `openapi/openapi.json`, the generated types, a new file in `migrations/`. ATS-007 reads the target criteria. |
| S4 | Files: the job page (`frontend/src/routes/_app/jobs/$jobId.tsx`; ATS-003 S6, S7, ATS-005 S4, ATS-006 S5, S6), the locale bundles. |
| S5 | Files: the job page, the matches page and the explanation panel (`frontend/src/routes/_app/jobs/`; ATS-006 S5, S6), the locale bundles. |

### S1. Reference profiles and the anonymization pipeline (backend; full gate)

Depends on: ATS-006 S1. Waits for: the ADR answers to B1, B2, and B3. Security-sensitive: personal data of non-candidates, a new permission. Delivers the API contract S4 builds on. Its pull request carries no spec change; this spec's PR added the `FEATURE_MAP.md` rows and the `GLOSSARY.md` entries.

1. Migration: `job_reference_profiles` (§5.1) under forced row-level security, with the limit of 3 per job. The schema test passes.
2. `jobs.calibrate` in the role matrix, `GET /v1/roles`, and its snapshot (§7.4). Tests: an `interviewer`, a `client_reviewer` (EE), and every API key get `403` on each operation of §7.1; a `hiring_manager` user succeeds.
3. `calibration::anonymize` with rules 1 to 9 of §6.2 (rule 1 on every format, rule 1b on `pdf` and `docx`, the age proxies and Education years of rule 6), the fail-closed second pass, `AnonymizedText` with its private constructor and the `trybuild` test that a `String` cannot reach a calibration gateway input (B2), and the Country Pack setting of §6.3. **Tests:** the committed vectors of every list in `en-US` and `pt-BR` (removed and kept), the loader test, one test per rule and per placeholder, the institution rule on in `us`, `eu`, and `br` and off in `generic`, and the warnings.
4. The operations of §7.1, with the upload extracting PDF and DOCX through ATS-006's extractor in its child process (B1). **Tests:** a profile without terms is `422 reference_profile.name_required` unless it is `model` with `no_real_person: true`, which is stored, audited, and warned; `no_real_person` on `internal` is `422`; the original bytes, the pre-anonymization text, and the redaction terms are in no table, object, job payload, log line, or `audit_logs` row (canary test over the database dump, the object store listing, and captured logs); a JPEG is `422 unsupported-file`; a fourth profile is `409`; `internal` without a term, a missing attestation, a request carrying a `label` member, and a too-long text are each `422` with their codes; labels are "Reference 1", "Reference 2", and a deleted profile's number is given to the next upload; a manual redaction that splits a placeholder is `422`; a confirmed profile refuses redactions; deleting is immediate.
5. **The canary proptest at the pipeline level (§6.9, S1),** at least 256 cases with every generator case of §6.9 (no-term `model`, `text` with and without a heading, repeated page headers and footers, unlabelled birth years, digit fragments), plus the PDF and DOCX canary fixtures (header, body, page header and footer, document properties, photo alternative text).
6. The shared schema components of §7.1.
7. **Proptest, zero cross-tenant access** covers `job_reference_profiles` and the new operations.

### S2. Extraction, reference embeddings, and the proposal (backend; full gate)

Depends on: S1, ATS-006 S3, ATS-003 S4. Waits for: the ADR answer to B7.

1. Migration: `reference_skill_embeddings` (§5.2) and `job_calibrations` (§5.3) under forced row-level security, with the partial unique indexes.
2. `infer_job_calibration_job` (§7.2): extraction with `calibration.extract` from `AnonymizedText` only, the extraction schema and its server normalization (§6.4), reference embeddings with reuse by digest, model, and dimensions, the committing re-checks, the pack fence of §7.2 with its two tests, and every failure code. The fake provider's `calibration.extract` rule (§7.5). **Tests:** the request snapshot holds the anonymized text only inside the delimiter with the label `reference_profile`; an answer with a member outside the schema, or a name over 120 or a description over 500 characters, fails `invalid_extraction` after the gateway's repair; an extracted item holding an email, a phone number, a date with a day, an age phrase, or a gendered word is dropped and counted, and never reaches the proposal; **institution canary:** in a `us` job, a fake provider answer whose skill name, position title, and domain description each carry a word of the institution list and a canary token is dropped and counted, and the canary is in neither the stored extraction nor the reference embeddings' inputs (the fake embedder's request log) nor the proposal, while the same answer in a `generic` job is kept; a profile deleted while the job runs leaves the calibration `discarded`; the Anthropic adapter gives `capability_unsupported`.
3. `calibration::propose` per §6.4 steps 1 to 8. **Tests:** support with 1, 2, and 3 references, including 1 of 2 unselected and 2 of 3 selected; a criterion covered by a job criterion by name and by similarity; an institution-named criterion dropped in `us` and kept in `generic`; a `block` finding ("young", "male", and a Portuguese vector) marks it `blocked` and unselected. **Proptest:** determinism and order independence; every proposed criterion has `1 <= support <= m`; a criterion is `selected` only when `2 * support > m` and it is not `blocked`, so with 2 references a criterion only one supports is never selected; at most 10; the default weights sum to 100.
4. The operations of §7.2, `audit_logs` rows, and the request audit canary: no anonymized text or skill name in `audit_logs` or logs. **Test:** an `interviewer` reads a `proposed` calibration and gets `proposal: null` and no label.
5. **Proptest, zero cross-tenant access** covers the new tables and operations.

### S3. Approval, target criteria, re-ranking, and the ranking diff (backend; full gate)

Depends on: S2, ATS-006 S4. Waits for: the ADR answers to B4, B5, and B6. Security-sensitive: candidate scoring and the AI audit chain's `weights`.

1. Migration: `jobs.calibration_version`, `application_fit_evaluations.calibration_version`, `calibration_ranking_snapshots` (§5.5) under forced row-level security.
2. `normalize_weights` extended to 30 inputs (its proptest extended) and `calibration::target_criteria` (§6.6). **Proptest:** target weights sum to 100, each at least 1; raising `share` never lowers a calibration criterion's target weight relative to a job criterion's; an uncalibrated job's target criteria equal its criteria.
3. ATS-006's evaluation, re-score, explanation, and their re-checks read the target criteria (§6.7). **Tests:** an uncalibrated job's evaluations are byte-identical before and after this slice; an evaluation that read the old target and commits after an approval stores nothing and is re-enqueued (interleaving test with barriers, no `sleep`); the AI audit row records `source` and `calibration_version`, and its chained `weights` hold no calibration criterion name or description (they are in the payload); the `fit.explain` request holds the calibration criteria's names and no reference text.
4. The operations of §7.3 (submit, approve, reject, remove), with the guardrail re-run, `calibration.stale`, `calibration.submission_changed`, the user-only rule, every separation-of-duties test §7.3 lists, in `draft` and in `open`, concurrent approvals (exactly one wins), a submission racing an approval (the approval with the old digest gets `409`), and removal. The automatic removal of §6.6 when the job's criteria go from none to some or from some to none, with its tests. The pack change rule of §6.3 (open calibrations discarded, the approved one re-checked and removed when it fails), the stored-row check with rule 9 under the current pack (§6.1 item 5), and the institution re-check on approve, with their tests. The effective share and weights of §6.6 and the digest's binding of the criterion count, with their tests at the limits. **Tests:** after an approval, every explanation of the job is stale (never served) and a new one is generated whose items may cite a calibration criterion; the ranking diff is `pending` until every application is re-scored, then `ready` with a deterministic order; approval triggers no provider call for a candidate (the fake provider's request count for candidate purposes is zero apart from `fit.explain`).
5. §6.1 item 6: closing or filling the job deletes its reference profiles in the same transaction.
6. The withdrawal purge, `purge_calibration_snapshot_job`, and the erasure provider for `calibration_ranking_snapshots` (§7.6), with ATS-006's withdraw, grant, late purge test extended to it. **Tests:** the ranking diff read after the withdrawal, after the re-grant, and before the purge shows the candidate on neither side (grant equality of §6.8); a snapshot write concurrent with a withdrawal (interleaving test with barriers, no `sleep`: the withdrawal and its purge commit and finish between the approval's read of the evaluations and its commit, and the other order) leaves no snapshot row whose `consent_grant_id` is not the active grant visible in the diff, and once `purge_calibration_snapshot_job` has run, storage holds no such row (asserted on the table, not through the diff); an approval copies no evaluation computed under an earlier grant.
7. **The canary proptest over the whole path (§6.9, S3)** with the echoing fake provider, the generator cases of §6.9, and every sink §6.9 lists, compared after normalization.
8. **Proptest, zero cross-tenant access** covers the new table and operations, including the diff.

### S4. Reference profiles on the job page (frontend)

Depends on: S1.

1. The job page gains a "Calibration" section (users with `jobs.calibrate`; hidden otherwise): the list of reference profiles with kind, label, status, and redaction counts, and "Add reference profile" (up to 3).
2. **The add dialog:** kind (`Internal: a current high performer`, `Model: a profile written for this job`), file or text (the label "Reference {n}" is set by the server and shown after upload), the person's name and other words to remove (required, with an explanation of why; for a model profile, the "This profile describes no real person" checkbox replaces them), and the attestation checkbox; the translated `422` and `409` messages.
3. **The review screen:** the anonymized text as text only, with every placeholder highlighted by category and a legend; the warnings; select a span and "Remove" adds a manual redaction; "Confirm anonymized text", with a short statement that the text is sent to the organization's AI provider only after confirmation; "Delete".
4. Every interactive element has a deterministic `data-testid` (REL-07); semantic tokens only.
5. Playwright E2E (`frontend/e2e/job-calibration-references.spec.ts`): add an internal PDF profile and a model text profile whose fixtures hold a name, email, phone, date of birth, pronouns, and a university; see each replaced by its placeholder and none of the planted values on the page; remove one more span by selection; confirm; try a fourth profile and see the limit message; delete one. In `en-US` and `pt-BR`, Light and Dark.

### S5. The approval screen, the ranking diff, and the epic's journey (frontend)

Depends on: S3, S4, ATS-006 S5, ATS-006 S6.

1. "Infer criteria" in the Calibration section, with the inferring state and the failure reason.
2. **The approval screen:** each proposed criterion with its kind, support ("2 of 2 reference profiles"), months since used, guardrail findings (a blocked one cannot be selected, with the finding's reason), and a checkbox; the criteria already covered by the job's own; the dropped institution count; weights with a live total and "Normalize to 100"; the share slider (hidden, at 100, when the job has no criteria of its own); and "Submit for approval" and "Discard" (users with `jobs.calibrate`). **A submitted calibration** shows the submitter, the selection, the weights, the share, and the effective share and weights the server computed (with a note when they differ from the share) read-only, with a summary of what approval does (updates the target criteria, refreshes explanations, re-ranks the applications), "Approve" and "Reject" for a `jobs.approve` holder who is not the submitter, and "Change and resubmit", which tells them a different person must then approve. The submitter sees "Awaiting approval" and no Approve action, unless they are an owner, who is told their approval is recorded as a self-approval. Users without `jobs.calibrate`, `jobs.manage`, or `jobs.approve` never see the proposal or a submission.
3. **The ranking diff:** after approval, a view of the job's applications with rank before and after, the change, the score before and after, and the explanation status, with the pending count while the re-score runs.
4. The job page shows the active calibration and its target criteria with their source, and "Remove calibration". The matches page and the explanation panel (ATS-006) label calibration criteria "From reference profiles".
5. Every interactive element has a deterministic `data-testid` (REL-07); semantic tokens only.
6. Playwright E2E (`frontend/e2e/job-calibration.spec.ts`), the epic's verification journey in one run, with the fake provider: create a job with a minimal description and one broad criterion, open it, add three applicants whose resumes the minimal job cannot tell apart, and see their scores; attach two reference profiles (one internal PDF, one model text) that share two skills and each hold one skill the other does not; confirm both; infer as a recruiter and see the shared skills proposed with support "2 of 2" and selected, and the other two with "1 of 2" and not selected; submit as the recruiter and see "Awaiting approval" and no Approve action; sign in as a hiring manager, change one weight and resubmit, and see that they can no longer approve; sign in as a second hiring manager and approve; see the ranking diff reach `ready` with the expected, deterministic order change; open an application and see a refreshed explanation that cites a criterion labelled "From reference profiles"; zero console errors. In `en-US` and `pt-BR`, Light and Dark.

## 10. Verification gate

Every slice passes the repository gate (`.claude/skills/verify/SKILL.md`) on its final commit, plus `cargo deny check licenses bans sources`. This epic adds no dependency.

- `proptest`: canary tokens never leave the pipeline (S1) and never reach embeddings, the target vector, or the extraction and explanation prompts (S3); proposal determinism (S2); target weights (S3).
- Playwright E2E per §9 S4 and S5, against the deterministic fake LLM provider and the test object store, with no real keys or accounts.

| Slice | `FEATURE_MAP.md` row (Feature) | E2E spec or test command | Gate mode |
| :--- | :--- | :--- | :--- |
| ATS-020 S1 | Reference profiles and the anonymization pipeline: `jobs.calibrate`, upload by PDF, DOCX, or text with the attestation and redaction terms, deterministic removal of names, contact details, dates of birth, ages, gender markers, photos, and (per Country Pack) educational institutions before anything is stored, review with manual redactions and confirmation, the epic's shared API schemas | `cargo test -p ats-core -p ats-api` (anonymization vectors, canary proptest at the pipeline level, nothing raw stored, permission tests, cross-tenant proptest) | Full (existing E2E suite) |
| ATS-020 S2 | Inferred criteria: `infer_job_calibration_job` with `calibration.extract` on anonymized text only, reference embeddings, the deterministic proposal with support, coverage, institution filter, and legal guardrail findings | `cargo test -p ats-core -p ats-api -p ats-workers` (request snapshot, proposal determinism proptest, guardrail on inferred criteria, cross-tenant proptest) | Full (existing E2E suite) |
| ATS-020 S3 | Calibration approval: target criteria and target vector, `calibration_version`, explanation invalidation, re-ranking with the ranking diff, purge and erasure of snapshots | `cargo test -p ats-core -p ats-api -p ats-workers` (end-to-end canary proptest, target weights proptest, interleaving, cross-tenant proptest) | Full (existing E2E suite) |
| ATS-020 S4 | Reference profiles on the job page: add, review the anonymized text, manual redaction, confirm, delete | `frontend/e2e/job-calibration-references.spec.ts` | Full (UI) |
| ATS-020 S5 | Calibration approval screen, ranking diff, calibration criteria labels, and the epic's verification journey | `frontend/e2e/job-calibration.spec.ts` | Full (UI) |

## 11. Decisions

### 11.1 Board questions

None. Every acceptance criterion of the epic is in a slice. Two limits of v1 are reported on the epic issue for the Board's information, not as questions: the anonymizer finds names by the terms the uploader gives and by document structure, not by recognizing names in free text, so the human review step is mandatory; and an organization whose provider has no embeddings (Anthropic) cannot infer criteria until ATS-006's Phase 2 adds a separate embedding provider.

### 11.2 Architecture decisions for the CTO (ADR)

| ID | Decision needed | What this spec assumes | Tickets it changes |
| :--- | :--- | :--- | :--- |
| B1 | Where the upload's extraction and anonymization run, and how the raw bytes, the pre-anonymization text, and the redaction terms are kept out of every store: the API process spawning ATS-006's extractor child process (A1) per request, request limits, and what happens on a timeout. | Synchronous in the upload request: the API spawns the A1 child process with its limits, receives the visible text page by page with a DOCX's header and footer parts marked (for rule 1b), anonymizes it in process, and inserts only the result. No object store write, no job payload. A timeout or a limit gives `422 validation-failed` (`reference_profile.unreadable`, `too_large`). Buffers are dropped at the end of the request. | S1 |
| B2 | The `AnonymizedText` type boundary: its constructors (the anonymizer, the manual redaction, and the repository read of a stored row), how a calibration gateway input is built only from it, and the `trybuild` test. | A newtype with private fields in `ats-core::calibration`; `ReferenceInput::new(&AnonymizedText)` is the only way to build the `reference_profile` untrusted input; the repository read re-runs the fail-closed pass and refuses a row that fails it, which the user sees as `failed` with `anonymization_outdated` (§6.1 item 5). | S1, S2 |
| B3 | The anonymization lists: file format, normalization (the guardrail's matcher of ADR 0005 §4, or a separate one), the `{number}` placeholder, the `AnonymizationProfile` in `CountryPack`, `anonymizer_version`, and the vectors' loader test. | The guardrail's matcher and file format under `country_packs/<id>/anonymization/`, one file per list and language, with the same loader test; `anonymizer_version` hashed like `rules_version`. | S1 |
| B4 | How ATS-006 reads the target criteria: the function every evaluation, re-score, explanation, and re-check calls; the criteria digest over target criteria and `calibration_version`; the calibration criteria's rows in `job_criterion_embeddings`; `normalize_weights` to 30 inputs. | One `ats-core` function, `calibration::target_criteria`, replaces every direct read of `requirements_json` criteria in ATS-006's code; the digest is a versioned canonical encoding; calibration criteria embeddings are stored at approval from the inference run's vectors. | S3 |
| B5 | The ranking snapshot and the diff: storage, the cursor, the consent filter, and the purge binding to `consent_grant_id`. | §5.5 as written; the diff joins the current evaluations; purge and erasure as ATS-006 §7.11; the race with withdrawal is closed by the post-commit `purge_calibration_snapshot_job` (§7.6), not by candidate locks, so the approval keeps ADR 0008 §3's order. | S3 |
| B6 | The AI audit `weights` of an evaluation with calibration: how `source` and `calibration_version` are recorded in the append-only, hash-chained encoding (ADR 0004 §4, ATS-006 A6). | ATS-006 A6's `components` member gains optional `criteria[].source` and `calibration_version` (`#[serde(default)]`), within the encoding version A6 introduces, so earlier rows stay verifiable. A calibration criterion's chained entry holds `criterion_id`, `source`, weight, and `calibration_version` only; its name and description are in the erasable payload (§6.7). | S3 |
| B7 | Rule-based fake answers for `calibration.extract` (ATS-006 A9's `respond_with`), and the test-only echoing provider of §6.9. | The fixture rule of §7.5 installed with `LLM_PROVIDER=fake`; the echoing rule installed only by the S3 test. | S2, S3 |

### 11.3 Made in this spec (product)

| ID | Decision |
| :--- | :--- |
| P1 | Anonymization is deterministic and runs before anything is stored; the original file, its raw text, and the person's name never persist anywhere. |
| P2 | A person confirms the anonymized text before any AI reads it, because no deterministic rule finds every name. |
| P3 | Calibration is scoring configuration, like ATS-006's match settings: it never changes what candidates or the public see on the job, so it needs its own explicit approval, not a new requisition approval. That approval follows the requisition's separation of duties: one person submits the selection, weights, and share, and a `jobs.approve` holder other than the submitter approves exactly that submission (an owner excepted, recorded); an approver who changes it becomes the submitter. Its criteria still pass the legal guardrail, and a `block` finding cannot be approved. |
| P4 | Recruiters and hiring managers attach references, run inferences, and submit calibrations (`jobs.calibrate`); a second person with `jobs.approve` approves what changes a score, on every job status. Removing a calibration returns the job to criteria a second person already approved, so one person with `jobs.manage` may do it. |
| P5 | Inferred criteria are proposed by how many references support them; a criterion only one of several references shows is not selected by default, so one person's quirks do not become the job's target. |
| P6 | School names are removed where the Country Pack says so (`us`, `eu`, `br` in v1), and a criterion naming an institution is never proposed there. |
| P7 | No reference profile outlives the job's search: it is deleted when the job is closed or filled, or at any time by a user. |
| P8 | Photos never enter the pipeline: image uploads are refused, and only a document's text layer is read. |

### 11.4 Assumptions on unmerged contracts

| Contract | Delivered by | Used by |
| :--- | :--- | :--- |
| The PDF and DOCX extractor in its child process with its limits and the hidden text rules (ATS-006 §6.2, A1); page boundaries and DOCX header and footer parts in its output (for rule 1b; if A1 does not return them, S1 adds them) | ATS-006 S1 | S1 |
| `FakeProvider::respond_with` and the fixture resume format (ATS-006 A9) | ATS-006 S1 | S2 |
| The text normalization and `sim` (ATS-006 §6.6, §6.7 step 1), `vector` storage (A4), `job_criterion_embeddings`, `application_fit_evaluations`, `evaluate_application_fit_job`, `rescore_job_fit` and their re-checks, the ranking order, `FitEvaluation`, the AI audit `weights` (A6), the withdrawal purge (§7.11) | ATS-006 S3 | S2, S3 |
| `explain_application_fit_job`, the input hash with `calibration_version` (ATS-006 §7.9) | ATS-006 S4 | S3 |
| The fake provider installed in the API with `LLM_PROVIDER=fake` (ADR 0005 §5), and the `ai-not-configured` problem type | ATS-003 S4 | S2 |
| The `unsupported-file` and `payload-too-large` problem types | ATS-005 S2 (before ATS-006 S1) | S1 |
| The job status transitions to `closed` and `filled`; `jobs.approve` and the `self-approval-not-allowed` problem type | ATS-003 S3 | S3 |
| The look-alike letter folding of the guardrail's matcher | ATS-003 S2b follow-up | S1 (applied when present; not a blocker) |
| The matches page and the application drawer's explanation panel | ATS-006 S5, S6 | S5 |

The ATS-006 spec (`docs/specs/resume-parsing-matching-and-explainability.md`, pull request #69) is not on `main` yet; its link resolves when that pull request merges. The contracts above are read from it as it stands, and the CTO re-checks each on `main` before assigning a slice that uses it.

Already on `main`: the LLM gateway with `complete`, `embed`, labelled untrusted inputs, and the fake provider (ATS-000); `AuthContext`, `TenantTx`, the role matrix, `PiiMasker`, the Country Packs (ATS-001); `audit_logs`, the AI audit log (ATS-002); `jobs` with weighted criteria, `normalize_weights`, and the legal guardrail with its matcher (ATS-003 S1, S2, S2b).

## 12. Phase 2

Beyond the epic's acceptance criteria; none of these is a slice of this epic.

- A preview of the re-ranking on the approval screen, before approving.
- Selecting a hired Talvoro candidate's resume as an internal reference profile (with that candidate's consent).
- Name recognition in free text without the uploader's terms, and gender carried by grammar.
- A notice to the reference person, and per-organization settings for the institution rule.
- Keeping the level of a degree while removing the institution.
- A seniority level suggested from the references' experience.
- Evidence quotes from the anonymized references on the approval screen, verified like ATS-006's citations.
- Reference profiles in languages other than `en-US` and `pt-BR`.

## 13. Glossary additions

Added to `GLOSSARY.md` by this spec's pull request, in a new "Job calibration" section.

- **Job calibration**: anchoring a job's match score to 1 to 3 anonymized reference profiles, through criteria one person submits and a second person approves.
- **Reference profile**: a resume of a current high performer (`internal`) or a profile written for the job (`model`), attached to a job to calibrate it. It is never a candidate.
- **Anonymization pipeline**: the deterministic rules that remove a reference profile's personal data before it is stored, embedded, or read by an AI.
- **Redaction term**: a word the uploader gives to be removed from a reference profile, such as the person's name. Required for every profile except a model profile attested to describe no real person. It is never stored.
- **Anonymized text**: a reference profile's text after the anonymization pipeline and any manual redactions; the only form of a reference profile Talvoro keeps or sends to a provider.
- **Placeholder**: the marker (`[name]`, `[contact]`, `[education]`, and so on) that replaces a removed span in anonymized text.
- **Reference embeddings**: the embeddings of the skills and domains extracted from a reference profile.
- **Inferred criterion**: a skill or domain criterion proposed from the reference profiles, with its support.
- **Support**: the number of reference profiles that show an inferred criterion.
- **Calibration criterion**: an inferred criterion that was submitted with its weight and approved by a second person.
- **Calibration submission**: the selection, weights, and share a user submits for approval; a different user with `jobs.approve` approves or rejects exactly that submission.
- **Calibration share**: the part of the target weight that calibration criteria carry against the job's own criteria.
- **Effective share**: the part of the target weight the calibration criteria really carry after weight normalization; it can be lower than the calibration share when the job has many criteria of its own.
- **Target criteria**: the criteria the match score uses: the job's own and its approved calibration criteria. With their embeddings they form the job's **target vector**.
- **Calibration version**: a counter on the job that changes on every approval or removal of a calibration; it invalidates the job's explanations.
- **Ranking diff**: the job's ranking just before an approval compared with the ranking after the re-score.
