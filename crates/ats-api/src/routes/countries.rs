//! `GET /v1/countries`: the country reference data of the Country Pack engine (spec §7.8, §8),
//! `GET /v1/countries/{country_code}/privacy-profile`: a country's privacy profile (consent and
//! privacy spec §6.2), and `GET /v1/countries/{country_code}/job-profile`: what a job located in
//! the country may state (job requisitions spec §6.1, §7.1).
//!
//! Public: they need no credential (spec §7.1 allowlist) and return no tenant data. Country names
//! come from the frontend's locale bundles, and notice texts from the privacy portal, not from
//! here.

use ats_core::country_packs::{
    CountryCode, CountryPackRegistry, DistanceUnit, NoticeKind, NoticeLocale, PrivacyProfile,
    Purpose, RangeRequired,
};
use axum::Json;
use axum::extract::Path;
use serde::Serialize;
use utoipa::ToSchema;

use crate::error::{ApiError, ProblemDetails};
use crate::routes::auth::DistanceUnitName;
use crate::routes::jobs::JobLanguageName;

/// Every officially assigned ISO 3166-1 alpha-2 code with its pack and defaults.
#[derive(Debug, Serialize, ToSchema)]
pub struct CountryList {
    /// In alphabetical order of `code`.
    pub countries: Vec<Country>,
}

/// One country's pack, regional defaults, and organization tax ID kind.
#[derive(Debug, Serialize, ToSchema)]
pub struct Country {
    /// ISO 3166-1 alpha-2, such as `BR`.
    pub code: String,
    /// The country pack that holds the country's rules: `us`, `eu`, `br`, or `generic`.
    pub pack_id: String,
    /// The default ISO 4217 currency of a new business unit, such as `BRL`.
    pub currency_code: String,
    /// The default distance unit of a new business unit.
    pub distance_unit: DistanceUnitName,
    /// The kind of tax ID a business unit in this country has, or `null` when it has none.
    pub organization_tax_id_kind: Option<TaxIdKindInfo>,
}

/// A kind of tax ID.
#[derive(Debug, Serialize, ToSchema)]
pub struct TaxIdKindInfo {
    /// The stable ID: `ein`, `vat`, `cnpj`, or `tax_id`.
    pub id: String,
    /// The `en-US` label, such as `EIN`, `VAT number`, or `CNPJ`.
    pub label: String,
}

/// List countries.
///
/// Every officially assigned ISO 3166-1 alpha-2 code with its country pack, default currency
/// and distance unit, and the kind of tax ID an organization has there. Needs no credential.
#[utoipa::path(
    get,
    path = "/v1/countries",
    tag = "countries",
    operation_id = "listCountries",
    responses(
        (status = 200, description = "Every assigned country, in alphabetical order of code.", body = CountryList),
    ),
)]
pub async fn list_countries() -> Json<CountryList> {
    Json(CountryList {
        countries: CountryCode::all().map(country).collect(),
    })
}

fn country(code: CountryCode) -> Country {
    let pack = CountryPackRegistry::for_country(code);
    let defaults = pack.defaults(code);
    Country {
        code: code.as_str().to_owned(),
        pack_id: pack.id().as_str().to_owned(),
        currency_code: defaults.currency_code.to_owned(),
        distance_unit: match defaults.distance_unit {
            DistanceUnit::Km => DistanceUnitName::Km,
            DistanceUnit::Mi => DistanceUnitName::Mi,
        },
        organization_tax_id_kind: pack
            .organization_tax_id_kind(code)
            .map(|kind| TaxIdKindInfo {
                id: kind.as_str().to_owned(),
                label: kind.label().to_owned(),
            }),
    }
}

/// A country's privacy profile, without notice texts.
#[derive(Debug, Serialize, ToSchema)]
pub struct CountryPrivacyProfile {
    /// ISO 3166-1 alpha-2, such as `DE`.
    pub country_code: String,
    /// The country pack that holds the country's rules: `us`, `eu`, `br`, or `generic`.
    pub pack_id: String,
    /// How many calendar days a request for each right may take to answer.
    pub response_days: RightsResponseDays,
    /// How long a candidate's data is kept after their last activity.
    pub retention: RetentionDays,
    /// Days after last activity during which records must be kept. An erasure requested in this
    /// period is scheduled for its end.
    pub legal_hold_days: u32,
    /// How many months a talent pool consent lasts before the candidate must renew it.
    pub talent_pool_validity_months: u32,
    /// The privacy notice and one notice per consent purpose, in that order.
    pub notices: Vec<NoticeVersion>,
}

/// Response deadlines per right, in calendar days.
#[derive(Debug, Serialize, ToSchema)]
pub struct RightsResponseDays {
    pub export: u32,
    pub erasure: u32,
    pub review: u32,
}

/// Retention after last activity, in days. Always `min_days <= default_days <= max_days`.
#[derive(Debug, Serialize, ToSchema)]
pub struct RetentionDays {
    /// The retention of a business unit that has not chosen one.
    pub default_days: u32,
    /// The shortest retention a business unit may choose.
    pub min_days: u32,
    /// The longest retention a business unit may choose.
    pub max_days: u32,
}

/// Which notice.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKindName {
    /// The privacy notice.
    Privacy,
    AiScoring,
    InterviewRecording,
    TalentPool,
}

/// A locale every notice is written in.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub enum NoticeLocaleName {
    #[serde(rename = "en-US")]
    EnUs,
    #[serde(rename = "pt-BR")]
    PtBr,
}

/// The current version of one notice and the hash of its text in each locale.
#[derive(Debug, Serialize, ToSchema)]
pub struct NoticeVersion {
    /// `privacy`, or the consent purpose the notice is for.
    pub kind: NoticeKindName,
    /// The current version.
    pub version: u32,
    /// For a purpose notice: a consent granted for an older version is not active. `null` for
    /// the privacy notice, which no consent refers to.
    pub min_valid_version: Option<u32>,
    /// One entry per locale, `en-US` first.
    pub locales: Vec<NoticeLocaleHash>,
}

/// The identity of one notice text.
#[derive(Debug, Serialize, ToSchema)]
pub struct NoticeLocaleHash {
    pub locale: NoticeLocaleName,
    /// The SHA-256 of the notice template in this locale, as 64 lowercase hex characters. It is
    /// the same for every organization: placeholders are filled after hashing.
    pub sha256: String,
}

/// Get a country's privacy profile.
///
/// The privacy rules of the country's pack: response deadlines per right, the retention rule,
/// the legal hold, the talent pool validity, and the current notice versions with their hashes,
/// without notice texts. Needs no credential.
#[utoipa::path(
    get,
    path = "/v1/countries/{country_code}/privacy-profile",
    tag = "countries",
    operation_id = "getCountryPrivacyProfile",
    params(("country_code" = String, Path, description = "An officially assigned ISO 3166-1 alpha-2 code, uppercase, such as `DE`.")),
    responses(
        (status = 200, description = "The country's privacy profile.", body = CountryPrivacyProfile),
        (status = 404, description = "Not Found: not an assigned ISO 3166-1 alpha-2 code in uppercase.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn get_country_privacy_profile(
    Path(country_code): Path<String>,
) -> Result<Json<CountryPrivacyProfile>, ApiError> {
    let country = CountryCode::parse(&country_code).ok_or(ApiError::NotFound)?;
    Ok(Json(privacy_profile(
        country,
        &CountryPackRegistry::privacy_profile(country),
    )))
}

fn privacy_profile(country: CountryCode, profile: &PrivacyProfile) -> CountryPrivacyProfile {
    CountryPrivacyProfile {
        country_code: country.as_str().to_owned(),
        pack_id: profile.pack.as_str().to_owned(),
        response_days: RightsResponseDays {
            export: profile.response_days.export,
            erasure: profile.response_days.erasure,
            review: profile.response_days.review,
        },
        retention: RetentionDays {
            default_days: profile.retention.default_days(),
            min_days: profile.retention.min_days(),
            max_days: profile.retention.max_days(),
        },
        legal_hold_days: profile.legal_hold_days,
        talent_pool_validity_months: profile.talent_pool_validity_months,
        notices: NoticeKind::ALL
            .into_iter()
            .map(|kind| NoticeVersion {
                kind: match kind {
                    NoticeKind::Privacy => NoticeKindName::Privacy,
                    NoticeKind::Purpose(Purpose::AiScoring) => NoticeKindName::AiScoring,
                    NoticeKind::Purpose(Purpose::InterviewRecording) => {
                        NoticeKindName::InterviewRecording
                    }
                    NoticeKind::Purpose(Purpose::TalentPool) => NoticeKindName::TalentPool,
                },
                version: profile.notices.version(kind),
                min_valid_version: match kind {
                    NoticeKind::Privacy => None,
                    NoticeKind::Purpose(purpose) => {
                        profile.min_valid_notice_version.get(&purpose).copied()
                    }
                },
                locales: NoticeLocale::ALL
                    .into_iter()
                    .map(|locale| NoticeLocaleHash {
                        locale: match locale {
                            NoticeLocale::EnUs => NoticeLocaleName::EnUs,
                            NoticeLocale::PtBr => NoticeLocaleName::PtBr,
                        },
                        sha256: profile.notices.get(kind, locale).sha256_hex(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// What a job located in a country may state.
#[derive(Debug, Serialize, ToSchema)]
pub struct CountryJobProfile {
    /// The country pack that holds the country's rules: `us`, `eu`, `br`, or `generic`.
    pub pack: String,
    /// The contract types of the pack, in the pack's order. A job's `contract_type` is one of
    /// these IDs.
    pub contract_types: Vec<ContractTypeInfo>,
    /// The languages a job's content may be written in.
    pub languages: Vec<JobLanguageName>,
    /// When a job in the country must state a salary range.
    pub pay_transparency: PayTransparencyBody,
    /// The legal guardrail's rule set of this build, such as `jr1-0123456789abcdef`. It changes
    /// whenever a rule, a phrase, or the matching changes.
    pub rules_version: String,
}

/// When a salary range is required.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RangeRequiredName {
    /// Every job needs a range.
    Always,
    /// No job needs one.
    Never,
    /// A job located in one of `subdivisions` needs one, and a remote job when
    /// `remote_requires_range` is true. An onsite or hybrid job without a subdivision cannot be
    /// checked, which is a `block` finding.
    BySubdivision,
}

/// A country's pay transparency rule.
#[derive(Debug, Serialize, ToSchema)]
pub struct PayTransparencyBody {
    pub range_required: RangeRequiredName,
    /// With `by_subdivision`: the ISO 3166-2 codes whose law requires a range, in alphabetical
    /// order. Empty otherwise.
    pub subdivisions: Vec<String>,
    /// With `by_subdivision`: whether a remote job needs a range wherever it is located.
    pub remote_requires_range: bool,
}

/// A contract type of a country pack.
#[derive(Debug, Serialize, ToSchema)]
pub struct ContractTypeInfo {
    /// Stable English `snake_case`, unique within the pack, such as `clt`.
    pub id: String,
    /// The `en-US` label. Other locales come from the frontend's locale bundles, by pack and ID.
    pub label: String,
}

/// Get a country's job profile.
///
/// The contract types of the country's pack, the languages a job may be written in, the pay
/// transparency rule, and the legal guardrail's rule set version. Needs no credential.
#[utoipa::path(
    get,
    path = "/v1/countries/{country_code}/job-profile",
    tag = "countries",
    operation_id = "getCountryJobProfile",
    params(("country_code" = String, Path, description = "An officially assigned ISO 3166-1 alpha-2 code, uppercase, such as `BR`.")),
    responses(
        (status = 200, description = "The country's job profile.", body = CountryJobProfile),
        (status = 404, description = "Not Found: not an assigned ISO 3166-1 alpha-2 code in uppercase.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn get_country_job_profile(
    Path(country_code): Path<String>,
) -> Result<Json<CountryJobProfile>, ApiError> {
    let country = CountryCode::parse(&country_code).ok_or(ApiError::NotFound)?;
    Ok(Json(CountryJobProfile {
        pack: CountryPackRegistry::for_country(country)
            .id()
            .as_str()
            .to_owned(),
        contract_types: CountryPackRegistry::contract_types(country)
            .iter()
            .map(|contract_type| ContractTypeInfo {
                id: contract_type.id.to_owned(),
                label: contract_type.label.to_owned(),
            })
            .collect(),
        languages: ats_core::jobs::JobLanguage::ALL
            .iter()
            .map(|&language| language.into())
            .collect(),
        pay_transparency: {
            let rule = CountryPackRegistry::pay_transparency(country);
            PayTransparencyBody {
                range_required: match rule.range_required {
                    RangeRequired::Always => RangeRequiredName::Always,
                    RangeRequired::Never => RangeRequiredName::Never,
                    RangeRequired::BySubdivision => RangeRequiredName::BySubdivision,
                },
                subdivisions: rule
                    .subdivisions
                    .iter()
                    .map(|code| (*code).to_owned())
                    .collect(),
                remote_requires_range: rule.remote_requires_range,
            }
        },
        rules_version: CountryPackRegistry::rules_version().to_owned(),
    }))
}
