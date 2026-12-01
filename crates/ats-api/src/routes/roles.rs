//! `GET /v1/roles`: the built-in roles and the role matrix, read-only (spec §6, §7.8).

use ats_core::auth::OrgRole;
use ats_core::auth::permissions::{self, BusinessUnitRole, MATRIX, OrgPermission, Permission};
use ats_core::extensions::Edition;
use axum::Json;
use serde::Serialize;
use utoipa::ToSchema;

use crate::auth::AuthContext;
use crate::error::{ApiError, ProblemDetails};
use crate::routes::auth::{BusinessUnitRoleName, EditionName, OrgRoleName};

/// The built-in roles and what each may do. The same in both editions.
#[derive(Debug, Serialize, ToSchema)]
pub struct RoleMatrix {
    /// One per user.
    pub organization_roles: Vec<OrganizationRoleInfo>,
    /// One per membership, for `member` users only.
    pub business_unit_roles: Vec<BusinessUnitRoleInfo>,
    /// Every permission, in a fixed order.
    pub permissions: Vec<PermissionInfo>,
}

/// An organization role.
#[derive(Debug, Serialize, ToSchema)]
pub struct OrganizationRoleInfo {
    pub id: OrgRoleName,
}

/// A business unit role.
#[derive(Debug, Serialize, ToSchema)]
pub struct BusinessUnitRoleInfo {
    pub id: BusinessUnitRoleName,
    /// The edition that can assign it: `enterprise` for `client_reviewer`.
    pub edition: EditionName,
}

/// Where a permission is checked.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PermissionScope {
    Organization,
    BusinessUnit,
}

/// One row of the matrix.
#[derive(Debug, Serialize, ToSchema)]
pub struct PermissionInfo {
    /// Such as `jobs.read`.
    pub id: String,
    pub scope: PermissionScope,
    /// For an organization permission, the organization roles that hold it (`member`: a member
    /// without any membership). For a business unit permission, the organization roles that
    /// hold it in every unit.
    pub organization_roles: Vec<OrgRoleName>,
    /// The business unit roles whose holders get it: organization-wide for an organization
    /// permission, in the membership's unit for a business unit permission.
    pub business_unit_roles: Vec<BusinessUnitRoleName>,
    /// The API key grants that hold it: `admin`, or a business unit role in its unit.
    pub api_key_grants: Vec<String>,
}

pub(crate) fn org_role_name(role: OrgRole) -> OrgRoleName {
    match role {
        OrgRole::Owner => OrgRoleName::Owner,
        OrgRole::Admin => OrgRoleName::Admin,
        OrgRole::Member => OrgRoleName::Member,
    }
}

pub(crate) fn unit_role_name(role: BusinessUnitRole) -> BusinessUnitRoleName {
    match role {
        BusinessUnitRole::Recruiter => BusinessUnitRoleName::Recruiter,
        BusinessUnitRole::HiringManager => BusinessUnitRoleName::HiringManager,
        BusinessUnitRole::Interviewer => BusinessUnitRoleName::Interviewer,
        BusinessUnitRole::ClientReviewer => BusinessUnitRoleName::ClientReviewer,
    }
}

pub(crate) fn org_role(name: OrgRoleName) -> OrgRole {
    match name {
        OrgRoleName::Owner => OrgRole::Owner,
        OrgRoleName::Admin => OrgRole::Admin,
        OrgRoleName::Member => OrgRole::Member,
    }
}

pub(crate) fn unit_role(name: BusinessUnitRoleName) -> BusinessUnitRole {
    match name {
        BusinessUnitRoleName::Recruiter => BusinessUnitRole::Recruiter,
        BusinessUnitRoleName::HiringManager => BusinessUnitRole::HiringManager,
        BusinessUnitRoleName::Interviewer => BusinessUnitRole::Interviewer,
        BusinessUnitRoleName::ClientReviewer => BusinessUnitRole::ClientReviewer,
    }
}

pub(crate) fn edition_name(edition: Edition) -> EditionName {
    match edition {
        Edition::Community => EditionName::Community,
        Edition::Enterprise => EditionName::Enterprise,
    }
}

/// The matrix as the API publishes it.
pub fn role_matrix() -> RoleMatrix {
    RoleMatrix {
        organization_roles: OrgRole::ALL
            .into_iter()
            .map(|role| OrganizationRoleInfo {
                id: org_role_name(role),
            })
            .collect(),
        business_unit_roles: BusinessUnitRole::ALL
            .into_iter()
            .map(|role| BusinessUnitRoleInfo {
                id: unit_role_name(role),
                edition: edition_name(role.edition()),
            })
            .collect(),
        permissions: MATRIX
            .iter()
            .map(|row| PermissionInfo {
                id: row.permission.as_str().to_owned(),
                scope: match row.permission {
                    Permission::Organization(_) => PermissionScope::Organization,
                    Permission::BusinessUnit(_) => PermissionScope::BusinessUnit,
                },
                organization_roles: row
                    .organization_roles
                    .iter()
                    .copied()
                    .map(org_role_name)
                    .collect(),
                business_unit_roles: row
                    .business_unit_roles
                    .iter()
                    .copied()
                    .map(unit_role_name)
                    .collect(),
                api_key_grants: permissions::api_key_grants(row.permission)
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            })
            .collect(),
    }
}

/// The role matrix.
///
/// The built-in organization roles, business unit roles, and the permissions each holds.
/// Read-only: roles cannot be edited. `client_reviewer` is listed in both editions and marked
/// `enterprise`. Needs `roles.read`.
#[utoipa::path(
    get,
    path = "/v1/roles",
    tag = "roles",
    operation_id = "getRoleMatrix",
    responses(
        (status = 200, description = "The role matrix.", body = RoleMatrix),
        (status = 401, description = "Unauthenticated: no session, or it expired or ended.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Forbidden: the role lacks `roles.read` (a member whose memberships are all `client_reviewer`).", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn get_roles(ctx: AuthContext) -> Result<Json<RoleMatrix>, ApiError> {
    ctx.require(OrgPermission::RolesRead)?;
    Ok(Json(role_matrix()))
}
