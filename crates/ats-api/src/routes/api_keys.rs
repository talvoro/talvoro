//! API keys (spec §7.7, ADR 0003 §4).
//!
//! An API key is an organization credential with one grant: organization-wide `admin`, or one
//! business unit role in one unit. The full key (`tlv_<key_id>_<secret>`) is in the creation
//! response only; lists show its display prefix `tlv_<key_id>`, which cannot authenticate, and
//! only the SHA-256 of the secret is stored. Every operation needs `api_keys.manage`, which only
//! owner and admin users hold: a key can never manage keys.
//!
//! The checks run in the order of every team route ([`crate::routes::team`]): IDs resolved in the
//! caller's organization (`404`), the permission (`403`), the edition (`403 enterprise-feature`
//! for a `client_reviewer` grant in the Community build), validation (`422`), then the
//! organization's invariants (`409`).
//!
//! Security events (spec §4) are logged at `info` with the event name, IDs, outcome, and
//! `trace_id`; never the key, its secret, or its name.

use ats_core::auth::api_keys::ApiKeyToken;
use ats_core::auth::permissions::{
    ApiKeyGrant, AuthError, BusinessUnitRole, NotGrantable, OrgPermission, UnitPermission,
};
use ats_core::ids::{ApiKeyId, BusinessUnitId};
use ats_core::repo;
use ats_core::repo::api_keys::{ApiKey, NewApiKey};
use ats_core::repo::business_units::BusinessUnit;
use axum::extract::{Path, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::AuthContext;
use crate::error::{ApiError, ApiJson, FieldError, ProblemDetails};
use crate::request_id::RequestId;
use crate::routes::auth::trace_id;
use crate::routes::team::path_id;

/// The most characters a key's name may have.
const MAX_NAME_CHARS: usize = 80;

const NAME_TAKEN: &str = "An API key that is not revoked already has this name.";

/// The role an API key acts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApiKeyRoleName {
    /// Organization-wide: the admin's permissions except `api_keys.manage`,
    /// `llm_credentials.manage`, and `privacy.manage`.
    Admin,
    Recruiter,
    HiringManager,
    Interviewer,
    /// Enterprise only, and only in an external-client unit, where the Enterprise build masks
    /// the PII it reads.
    ClientReviewer,
}

impl ApiKeyRoleName {
    fn unit_role(self) -> Option<BusinessUnitRole> {
        match self {
            Self::Admin => None,
            Self::Recruiter => Some(BusinessUnitRole::Recruiter),
            Self::HiringManager => Some(BusinessUnitRole::HiringManager),
            Self::Interviewer => Some(BusinessUnitRole::Interviewer),
            Self::ClientReviewer => Some(BusinessUnitRole::ClientReviewer),
        }
    }
}

/// What an API key may do: organization-wide `admin` (no `business_unit_id`), or one business
/// unit role in one unit.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ApiKeyGrantBody {
    pub role: ApiKeyRoleName,
    /// The unit of a business unit role; absent or `null` for `admin`.
    #[serde(default)]
    #[schema(value_type = Option<String>, format = "uuid")]
    pub business_unit_id: Option<Uuid>,
}

/// The grant as the API shows it.
pub fn grant_body(grant: &ApiKeyGrant) -> ApiKeyGrantBody {
    match *grant {
        ApiKeyGrant::OrganizationAdmin => ApiKeyGrantBody {
            role: ApiKeyRoleName::Admin,
            business_unit_id: None,
        },
        ApiKeyGrant::BusinessUnit {
            business_unit_id,
            role,
        } => ApiKeyGrantBody {
            role: match role {
                BusinessUnitRole::Recruiter => ApiKeyRoleName::Recruiter,
                BusinessUnitRole::HiringManager => ApiKeyRoleName::HiringManager,
                BusinessUnitRole::Interviewer => ApiKeyRoleName::Interviewer,
                BusinessUnitRole::ClientReviewer => ApiKeyRoleName::ClientReviewer,
            },
            business_unit_id: Some(business_unit_id.as_uuid()),
        },
    }
}

/// An API key, without the key itself.
#[derive(Debug, Serialize, ToSchema)]
pub struct ApiKeyBody {
    #[schema(value_type = String, format = "uuid")]
    pub id: Uuid,
    pub name: String,
    /// `tlv_<key_id>`: identifies the key and cannot authenticate.
    pub display_prefix: String,
    pub grant: ApiKeyGrantBody,
    /// The user who created the key. The key keeps working when that user is deactivated.
    #[schema(value_type = String, format = "uuid")]
    pub created_by: Uuid,
    #[schema(format = "date-time")]
    pub created_at: String,
    /// Recorded at most once per minute; `null` until the key is first used.
    #[schema(format = "date-time")]
    pub last_used_at: Option<String>,
    /// `null` for a key that does not expire.
    #[schema(format = "date-time")]
    pub expires_at: Option<String>,
    /// `null` until the key is revoked.
    #[schema(format = "date-time")]
    pub revoked_at: Option<String>,
}

/// The organization's API keys.
#[derive(Debug, Serialize, ToSchema)]
pub struct ApiKeyList {
    /// Newest first, revoked and expired keys included.
    pub api_keys: Vec<ApiKeyBody>,
}

/// A new API key.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateApiKey {
    /// 1 to 80 characters after trimming, unique among the organization's keys that are not
    /// revoked.
    pub name: String,
    pub grant: ApiKeyGrantBody,
    /// An RFC 3339 timestamp in the future; absent or `null` for a key that does not expire.
    #[serde(default)]
    #[schema(format = "date-time")]
    pub expires_at: Option<String>,
}

/// A created API key and the full key, shown this once.
// `Debug` never shows the key.
#[derive(Serialize, ToSchema)]
pub struct CreatedApiKey {
    pub api_key: ApiKeyBody,
    /// `tlv_<key_id>_<secret>`, for `Authorization: Bearer`. Returned only in this response:
    /// it is never stored or shown again.
    pub key: String,
}

impl std::fmt::Debug for CreatedApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreatedApiKey")
            .field("api_key", &self.api_key)
            .field("key", &"[REDACTED]")
            .finish()
    }
}

pub fn body(key: ApiKey) -> ApiKeyBody {
    ApiKeyBody {
        id: key.id.as_uuid(),
        display_prefix: key.display_prefix,
        grant: grant_body(&key.grant),
        created_by: key.created_by.as_uuid(),
        created_at: key.created_at.to_string(),
        last_used_at: key.last_used_at.map(|at| at.to_string()),
        expires_at: key.expires_at.map(|at| at.to_string()),
        revoked_at: key.revoked_at.map(|at| at.to_string()),
        name: key.name,
    }
}

/// A key name: 1 to 80 characters after trimming, no control characters. Returns it trimmed.
fn valid_name(value: &str) -> Result<String, FieldError> {
    let trimmed = value.trim();
    let chars = trimmed.chars().count();
    if chars == 0 || chars > MAX_NAME_CHARS {
        return Err(FieldError::with_code(
            "/name",
            "name.invalid_length",
            "The name must be 1 to 80 characters long.",
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(FieldError::with_code(
            "/name",
            "name.control_characters",
            "The name must not contain control characters.",
        ));
    }
    Ok(trimmed.to_owned())
}

/// The grant a request asks for, its unit loaded, before validation.
struct RequestedGrant {
    role: ApiKeyRoleName,
    unit: Option<BusinessUnit>,
}

impl RequestedGrant {
    /// Step 1: loads the unit in the caller's organization. A unit of another organization, an
    /// unknown one, and, for a business unit key caller, any unit but its own are `404`.
    async fn resolve(
        ctx: &AuthContext,
        tx: &mut ats_core::tenancy::TenantTx,
        grant: &ApiKeyGrantBody,
    ) -> Result<Self, ApiError> {
        let unit = match grant.business_unit_id {
            Some(id) => {
                let unit = repo::business_units::get(tx, BusinessUnitId::from_uuid(id))
                    .await?
                    .ok_or(ApiError::NotFound)?;
                if let Err(AuthError::NotFound) =
                    ctx.require_in(unit.id, UnitPermission::BusinessUnitRead)
                {
                    return Err(ApiError::NotFound);
                }
                Some(unit)
            }
            None => None,
        };
        Ok(Self {
            role: grant.role,
            unit,
        })
    }

    /// Step 3: a role the build does not grant is an Enterprise feature.
    fn check_edition(&self, edition: ats_core::extensions::Edition) -> Result<(), ApiError> {
        let Some(role) = self.role.unit_role() else {
            return Ok(());
        };
        let external = self
            .unit
            .as_ref()
            .is_some_and(|unit| unit.is_external_client);
        if role.grantable_in(edition, external) == Err(NotGrantable::EnterpriseOnly) {
            return Err(ApiError::EnterpriseFeature);
        }
        Ok(())
    }

    /// Step 4: `admin` has no unit; a business unit role has exactly one, not archived, and
    /// `client_reviewer` only in an external-client unit.
    fn validate(
        self,
        edition: ats_core::extensions::Edition,
    ) -> Result<ApiKeyGrant, Vec<FieldError>> {
        match (self.role.unit_role(), self.unit) {
            (None, None) => Ok(ApiKeyGrant::OrganizationAdmin),
            (None, Some(_)) => Err(vec![FieldError::with_code(
                "/grant/business_unit_id",
                "grant.business_unit_id.not_allowed",
                "An admin key acts in the whole organization and names no business unit.",
            )]),
            (Some(_), None) => Err(vec![FieldError::with_code(
                "/grant/business_unit_id",
                "grant.business_unit_id.required",
                "A business unit role needs the business unit it acts in.",
            )]),
            (Some(role), Some(unit)) => {
                let mut errors = Vec::new();
                if unit.is_archived() {
                    errors.push(FieldError::with_code(
                        "/grant/business_unit_id",
                        "grant.business_unit_id.archived",
                        "The business unit is archived and takes no new API keys.",
                    ));
                }
                if role.grantable_in(edition, unit.is_external_client)
                    == Err(NotGrantable::NotExternalClient)
                {
                    errors.push(FieldError::with_code(
                        "/grant/role",
                        "grant.role.client_reviewer_not_external",
                        "Client reviewers exist only in external-client business units.",
                    ));
                }
                if errors.is_empty() {
                    Ok(ApiKeyGrant::BusinessUnit {
                        business_unit_id: unit.id,
                        role,
                    })
                } else {
                    Err(errors)
                }
            }
        }
    }
}

/// An expiry in the future, or `None`.
fn valid_expiry(value: Option<&str>, now: Timestamp) -> Result<Option<Timestamp>, FieldError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let at: Timestamp = value.parse().map_err(|_| {
        FieldError::with_code(
            "/expires_at",
            "expires_at.invalid",
            "The expiry must be an RFC 3339 timestamp, such as 2027-01-31T00:00:00Z.",
        )
    })?;
    if at <= now {
        return Err(FieldError::with_code(
            "/expires_at",
            "expires_at.in_past",
            "The expiry must be in the future.",
        ));
    }
    Ok(Some(at))
}

fn grant_name(grant: &ApiKeyGrant) -> &'static str {
    match grant {
        ApiKeyGrant::OrganizationAdmin => "admin",
        ApiKeyGrant::BusinessUnit { role, .. } => role.as_str(),
    }
}

/// Create an API key.
///
/// Returns the full key `tlv_<key_id>_<secret>` in this response only. Its grant is
/// organization-wide `admin`, or one business unit role in one unit; `client_reviewer` only in
/// the Enterprise build and in an external-client unit. Needs `api_keys.manage`, which keys never
/// hold.
#[utoipa::path(
    post,
    path = "/v1/api-keys",
    tag = "api-keys",
    operation_id = "createApiKey",
    request_body = CreateApiKey,
    responses(
        (status = 201, description = "Created. The only response that carries the full key.", body = CreatedApiKey),
        (status = 401, description = "Unauthenticated: no session or API key, or it expired, ended, or was revoked.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Forbidden: the caller lacks `api_keys.manage`; or Enterprise Feature: a `client_reviewer` grant in the Community build; or CSRF Rejected: `Origin` is missing or not the public origin.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Not Found: the grant's business unit is not in the caller's organization.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 409, description = "Conflict: a key that is not revoked already has this name.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 422, description = "Validation Failed. Codes: `name.invalid_length`, `name.control_characters`, `grant.business_unit_id.not_allowed`, `grant.business_unit_id.required`, `grant.business_unit_id.archived`, `grant.role.client_reviewer_not_external`, `expires_at.invalid`, `expires_at.in_past`; or a field is missing, unknown, or of the wrong type.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn create_api_key(
    State(state): State<AppState>,
    request_id: Option<Extension<RequestId>>,
    ctx: AuthContext,
    ApiJson(request): ApiJson<CreateApiKey>,
) -> Result<Response, ApiError> {
    let mut tx = ctx.tenant_tx().await?;
    let requested = RequestedGrant::resolve(&ctx, &mut tx, &request.grant).await?;
    ctx.require(OrgPermission::ApiKeysManage)?;
    let edition = state.extensions.edition;
    requested.check_edition(edition)?;

    let now = state.clock.now();
    let mut errors = Vec::new();
    let name = valid_name(&request.name).map_err(|e| errors.push(e)).ok();
    let grant = requested
        .validate(edition)
        .map_err(|issues| errors.extend(issues))
        .ok();
    let expires_at = valid_expiry(request.expires_at.as_deref(), now)
        .map_err(|e| errors.push(e))
        .ok();
    let (Some(name), Some(grant), Some(expires_at)) = (name, grant, expires_at) else {
        return Err(ApiError::Validation(errors));
    };
    // Keys never hold `api_keys.manage`, so the creator is always a signed-in user.
    let created_by = ctx.user_id().ok_or(ApiError::Forbidden)?;

    repo::organizations::lock(&mut tx).await?;
    if repo::api_keys::name_taken(&mut tx, &name).await? {
        return Err(ApiError::Conflict { detail: NAME_TAKEN });
    }
    let token = ApiKeyToken::generate();
    let key = repo::api_keys::create(
        &mut tx,
        &NewApiKey {
            id: ApiKeyId::new(),
            token: &token,
            name: &name,
            grant,
            created_by,
            now,
            expires_at,
        },
    )
    .await?;
    tx.commit().await?;
    tracing::info!(
        event = "api_key.created",
        outcome = "success",
        organization_id = %ctx.organization_id,
        user_id = %created_by,
        api_key_id = %key.id,
        grant = grant_name(&key.grant),
        business_unit_id = ?grant_unit(&key.grant).map(|id| id.to_string()),
        trace_id = trace_id(&request_id),
        "security event"
    );
    let mut response = (
        StatusCode::CREATED,
        Json(CreatedApiKey {
            api_key: body(key),
            key: token.expose().to_owned(),
        }),
    )
        .into_response();
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

fn grant_unit(grant: &ApiKeyGrant) -> Option<BusinessUnitId> {
    match grant {
        ApiKeyGrant::OrganizationAdmin => None,
        ApiKeyGrant::BusinessUnit {
            business_unit_id, ..
        } => Some(*business_unit_id),
    }
}

/// List API keys.
///
/// Every key of the organization, newest first, revoked and expired ones included. Never the key
/// itself: the display prefix `tlv_<key_id>` identifies it. Needs `api_keys.manage`.
#[utoipa::path(
    get,
    path = "/v1/api-keys",
    tag = "api-keys",
    operation_id = "listApiKeys",
    responses(
        (status = 200, description = "The organization's keys, without their secrets.", body = ApiKeyList),
        (status = 401, description = "Unauthenticated: no session or API key, or it expired, ended, or was revoked.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Forbidden: the caller lacks `api_keys.manage`.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn list_api_keys(ctx: AuthContext) -> Result<Json<ApiKeyList>, ApiError> {
    ctx.require(OrgPermission::ApiKeysManage)?;
    let mut tx = ctx.tenant_tx().await?;
    let keys = repo::api_keys::list(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(ApiKeyList {
        api_keys: keys.into_iter().map(body).collect(),
    }))
}

/// Revoke an API key.
///
/// Takes effect at once: the next request with the key gets `401`. Idempotent: revoking a
/// revoked key changes nothing and still answers `204`. Needs `api_keys.manage`.
#[utoipa::path(
    delete,
    path = "/v1/api-keys/{api_key_id}",
    tag = "api-keys",
    operation_id = "revokeApiKey",
    params(("api_key_id" = String, Path, format = "uuid", description = "The key's ID (not its key ID).")),
    responses(
        (status = 204, description = "Revoked, now or before."),
        (status = 401, description = "Unauthenticated: no session or API key, or it expired, ended, or was revoked.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Forbidden: the caller lacks `api_keys.manage`; or CSRF Rejected: `Origin` is missing or not the public origin.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Not Found: no key with this ID in the caller's organization.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn revoke_api_key(
    State(state): State<AppState>,
    request_id: Option<Extension<RequestId>>,
    ctx: AuthContext,
    Path(raw_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let id = ApiKeyId::from_uuid(path_id(&raw_id)?);
    let mut tx = ctx.tenant_tx().await?;
    let key = repo::api_keys::get(&mut tx, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    ctx.require(OrgPermission::ApiKeysManage)?;
    let already = key.revoked_at.is_some();
    if !already {
        repo::api_keys::revoke(&mut tx, id, state.clock.now())
            .await?
            .ok_or(ApiError::NotFound)?;
    }
    tx.commit().await?;
    if !already {
        tracing::info!(
            event = "api_key.revoked",
            outcome = "success",
            organization_id = %ctx.organization_id,
            user_id = ctx.user_id().map(tracing::field::display),
            api_key_id = %id,
            trace_id = trace_id(&request_id),
            "security event"
        );
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_bounded() {
        assert_eq!(valid_name("  CI pipeline ").unwrap(), "CI pipeline");
        assert_eq!(valid_name(&"x".repeat(80)).unwrap().len(), 80);
        for bad in ["", "   ", &"x".repeat(81)] {
            assert_eq!(
                valid_name(bad).unwrap_err().code.as_deref(),
                Some("name.invalid_length")
            );
        }
        assert_eq!(
            valid_name("a\u{7}b").unwrap_err().code.as_deref(),
            Some("name.control_characters")
        );
    }

    #[test]
    fn expiries_must_be_future_timestamps() {
        let now: Timestamp = "2026-12-01T00:00:00Z".parse().unwrap();
        assert_eq!(valid_expiry(None, now).unwrap(), None);
        assert_eq!(
            valid_expiry(Some("2026-12-02T00:00:00Z"), now).unwrap(),
            Some("2026-12-02T00:00:00Z".parse().unwrap())
        );
        for (value, code) in [
            ("2026-12-01T00:00:00Z", "expires_at.in_past"),
            ("2026-11-01T00:00:00Z", "expires_at.in_past"),
            ("tomorrow", "expires_at.invalid"),
            ("2026-12-02", "expires_at.invalid"),
        ] {
            assert_eq!(
                valid_expiry(Some(value), now).unwrap_err().code.as_deref(),
                Some(code),
                "{value}"
            );
        }
    }

    #[test]
    fn grants_round_trip_through_their_bodies() {
        let unit = BusinessUnitId::new();
        assert_eq!(
            grant_body(&ApiKeyGrant::OrganizationAdmin).role,
            ApiKeyRoleName::Admin
        );
        for role in BusinessUnitRole::ALL {
            let body = grant_body(&ApiKeyGrant::BusinessUnit {
                business_unit_id: unit,
                role,
            });
            assert_eq!(body.role.unit_role(), Some(role));
            assert_eq!(body.business_unit_id, Some(unit.as_uuid()));
        }
    }

    #[test]
    fn the_created_key_never_shows_in_debug() {
        let token = ApiKeyToken::generate();
        let created = CreatedApiKey {
            api_key: ApiKeyBody {
                id: Uuid::new_v4(),
                name: "CI".to_owned(),
                display_prefix: token.display_prefix(),
                grant: grant_body(&ApiKeyGrant::OrganizationAdmin),
                created_by: Uuid::new_v4(),
                created_at: "2026-12-01T00:00:00Z".to_owned(),
                last_used_at: None,
                expires_at: None,
                revoked_at: None,
            },
            key: token.expose().to_owned(),
        };
        assert!(!format!("{created:?}").contains(token.expose()));
    }
}
