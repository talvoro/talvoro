//! The caller's organization (spec §7.6).

use ats_core::auth::permissions::OrgPermission;
use ats_core::business_units::{name_issue, valid_name};
use ats_core::repo;
use axum::Json;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::AuthContext;
use crate::error::{ApiError, ApiJson, FieldError, ProblemDetails};

/// The caller's organization.
#[derive(Debug, Serialize, ToSchema)]
pub struct Organization {
    #[schema(value_type = String, format = "uuid")]
    pub id: Uuid,
    /// Fixed at creation.
    pub slug: String,
    pub name: String,
    #[schema(format = "date-time")]
    pub created_at: String,
}

/// The fields of the organization that may change. The slug never changes.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateOrganization {
    /// 1 to 120 characters after trimming.
    pub name: String,
}

fn body(organization: repo::organizations::Organization) -> Organization {
    Organization {
        id: organization.id.as_uuid(),
        slug: organization.slug,
        name: organization.name,
        created_at: organization.created_at.to_string(),
    }
}

/// The organization.
///
/// The caller's organization. Every signed-in user holds `organization.read`.
#[utoipa::path(
    get,
    path = "/v1/organization",
    tag = "organization",
    operation_id = "getOrganization",
    responses(
        (status = 200, description = "The caller's organization.", body = Organization),
        (status = 401, description = "Unauthenticated: no session, or it expired or ended.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Forbidden: the role lacks `organization.read`.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn get_organization(ctx: AuthContext) -> Result<Json<Organization>, ApiError> {
    ctx.require(OrgPermission::OrganizationRead)?;
    let mut tx = ctx.tenant_tx().await?;
    let organization = repo::organizations::current(&mut tx)
        .await?
        .ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(body(organization)))
}

/// Rename the organization.
///
/// Needs `organization.manage`. The slug cannot change.
#[utoipa::path(
    patch,
    path = "/v1/organization",
    tag = "organization",
    operation_id = "updateOrganization",
    request_body = UpdateOrganization,
    responses(
        (status = 200, description = "The organization after the change.", body = Organization),
        (status = 401, description = "Unauthenticated: no session, or it expired or ended.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Forbidden: the role lacks `organization.manage`; or CSRF Rejected: `Origin` is missing or not the public origin.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 422, description = "Validation Failed: `name` is not 1 to 120 characters (`name.invalid_length`), or a field is missing, unknown, or of the wrong type.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn update_organization(
    ctx: AuthContext,
    ApiJson(request): ApiJson<UpdateOrganization>,
) -> Result<Json<Organization>, ApiError> {
    ctx.require(OrgPermission::OrganizationManage)?;
    let name = valid_name(&request.name)
        .ok_or_else(|| ApiError::Validation(vec![FieldError::from(name_issue("/name"))]))?;
    let mut tx = ctx.tenant_tx().await?;
    repo::organizations::rename(&mut tx, &name).await?;
    let organization = repo::organizations::current(&mut tx)
        .await?
        .ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(body(organization)))
}
