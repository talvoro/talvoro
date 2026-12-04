//! Users and their memberships (spec §5.3, §5.4, §7.5): list, rename, change roles and
//! business unit memberships, deactivate, and reactivate.
//!
//! The organization always keeps at least one active owner: demoting or deactivating the last
//! one is `409 conflict`, and nobody deactivates themselves. These checks run with the
//! organization's row locked, so two concurrent changes cannot both pass them. Deactivating a
//! user ends every session of theirs in the same transaction, before the response is sent.
//!
//! Security events (spec §4) are logged at `info` with IDs only: never an email or a name.

use std::collections::BTreeMap;

use ats_core::auth::permissions::{BusinessUnitFilter, BusinessUnitRole, OrgPermission};
use ats_core::auth::{OrgRole, UserStatus, validate};
use ats_core::ids::{BusinessUnitId, UserId};
use ats_core::repo;
use ats_core::repo::users::User;
use ats_core::tenancy::TenantTx;
use axum::extract::{Path, Query, State};
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::AuthContext;
use crate::error::{ApiError, ApiJson, ProblemDetails};
use crate::request_id::RequestId;
use crate::routes::auth::{OrgRoleName, trace_id};
use crate::routes::roles::{org_role, org_role_name};
use crate::routes::team::{
    MembershipBody, invalid_field, membership_bodies, non_member_memberships, path_id,
    require_manage_role, resolve_memberships,
};

const LAST_OWNER: &str =
    "This is the organization's last active owner; an organization keeps at least one.";
const SELF_DEACTIVATION: &str = "You cannot deactivate your own account.";

/// A user's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UserStatusName {
    Active,
    Deactivated,
}

fn status_name(status: UserStatus) -> UserStatusName {
    match status {
        UserStatus::Active => UserStatusName::Active,
        UserStatus::Deactivated => UserStatusName::Deactivated,
    }
}

/// A user of the caller's organization.
#[derive(Serialize, ToSchema)]
pub struct UserBody {
    #[schema(value_type = String, format = "uuid")]
    pub id: Uuid,
    // Personal data: never log it.
    pub email: String,
    pub display_name: String,
    pub org_role: OrgRoleName,
    pub status: UserStatusName,
    /// The user's memberships in the business units the caller can read. Empty for owners and
    /// admins, who act in every unit.
    pub memberships: Vec<MembershipBody>,
    #[schema(format = "date-time")]
    pub last_sign_in_at: Option<String>,
    #[schema(format = "date-time")]
    pub created_at: String,
}

impl std::fmt::Debug for UserBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserBody")
            .field("id", &self.id)
            .field("email", &"[REDACTED]")
            .field("display_name", &"[REDACTED]")
            .field("org_role", &self.org_role)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// Users of the caller's organization.
#[derive(Debug, Serialize, ToSchema)]
pub struct UserList {
    /// By name.
    pub users: Vec<UserBody>,
}

/// Query parameters of the list.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListUsersQuery {
    /// Only users with this status. Default: every user.
    #[serde(default)]
    pub status: Option<UserStatusName>,
}

/// Changes to a user. A missing member keeps its value.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateUser {
    /// 1 to 120 characters after trimming.
    #[serde(default)]
    #[schema(nullable = false)]
    pub display_name: Option<String>,
    /// Making or changing an owner needs `owners.manage`. Promoting a member to `admin` or
    /// `owner` removes their memberships.
    #[serde(default)]
    #[schema(nullable = false)]
    pub org_role: Option<OrgRoleName>,
}

impl std::fmt::Debug for UpdateUser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdateUser")
            .field(
                "display_name",
                &self.display_name.as_ref().map(|_| "[REDACTED]"),
            )
            .field("org_role", &self.org_role)
            .finish()
    }
}

fn body(
    user: User,
    memberships: &BTreeMap<BusinessUnitId, BusinessUnitRole>,
    visible: &BusinessUnitFilter,
) -> UserBody {
    let shown: BTreeMap<_, _> = memberships
        .iter()
        .filter(|(unit, _)| visible.contains(**unit))
        .map(|(unit, role)| (*unit, *role))
        .collect();
    UserBody {
        id: user.id.as_uuid(),
        email: user.email,
        display_name: user.display_name,
        org_role: org_role_name(user.org_role),
        status: status_name(user.status),
        memberships: membership_bodies(&shown),
        last_sign_in_at: user.last_sign_in_at.map(|at| at.to_string()),
        created_at: user.created_at.to_string(),
    }
}

/// One user as the caller sees them, read in `tx`.
async fn user_body(ctx: &AuthContext, tx: &mut TenantTx, id: UserId) -> Result<UserBody, ApiError> {
    let user = repo::users::get(tx, id).await?.ok_or(ApiError::NotFound)?;
    let memberships = repo::memberships::for_user(tx, id).await?;
    Ok(body(user, &memberships, &ctx.visible_business_units()))
}

/// Finds the target in the caller's organization before taking its write lock.
async fn find_user(tx: &mut TenantTx, id: UserId) -> Result<User, ApiError> {
    repo::users::get(tx, id).await?.ok_or(ApiError::NotFound)
}

/// Reads the target again under the organization lock, so its role cannot change between
/// authorization and the write.
async fn locked_user(tx: &mut TenantTx, id: UserId) -> Result<User, ApiError> {
    repo::organizations::lock(tx).await?;
    find_user(tx, id).await
}

/// `409` when `user` is an active owner and the organization has no other.
async fn keep_an_owner(tx: &mut TenantTx, user: &User) -> Result<(), ApiError> {
    if user.org_role == OrgRole::Owner
        && user.status == UserStatus::Active
        && repo::users::count_active_owners(tx).await? <= 1
    {
        return Err(ApiError::Conflict { detail: LAST_OWNER });
    }
    Ok(())
}

/// List users.
///
/// The users of the caller's organization by name, with their organization role, status, and
/// the memberships the caller can see. Needs `users.read`.
#[utoipa::path(
    get,
    path = "/v1/users",
    tag = "team",
    operation_id = "listUsers",
    params(ListUsersQuery),
    responses(
        (status = 200, description = "The users.", body = UserList),
        (status = 400, description = "Malformed Request: a query parameter has the wrong value.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 401, description = "Unauthenticated: no session, or it expired or ended.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Forbidden: the role lacks `users.read`.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn list_users(
    ctx: AuthContext,
    Query(query): Query<ListUsersQuery>,
) -> Result<Json<UserList>, ApiError> {
    ctx.require(OrgPermission::UsersRead)?;
    let status = query.status.map(|status| match status {
        UserStatusName::Active => UserStatus::Active,
        UserStatusName::Deactivated => UserStatus::Deactivated,
    });
    let mut tx = ctx.tenant_tx().await?;
    let users = repo::users::list(&mut tx, status).await?;
    let memberships = repo::memberships::all(&mut tx).await?;
    tx.commit().await?;
    let visible = ctx.visible_business_units();
    let none = BTreeMap::new();
    Ok(Json(UserList {
        users: users
            .into_iter()
            .map(|user| {
                let held = memberships.get(&user.id).unwrap_or(&none);
                body(user, held, &visible)
            })
            .collect(),
    }))
}

/// Change a user.
///
/// The display name and the organization role. Needs `users.manage`, and `owners.manage` when
/// the user is or becomes an owner. Promoting a member to `admin` or `owner` removes their
/// memberships; demoting to `member` leaves them with none until they are set. Only a user
/// session can change an owner or admin, or promote a user to either role. An API key can edit
/// a member user who remains a member.
#[utoipa::path(
    patch,
    path = "/v1/users/{user_id}",
    tag = "team",
    operation_id = "updateUser",
    params(("user_id" = String, Path, format = "uuid", description = "The user's ID.")),
    request_body = UpdateUser,
    responses(
        (status = 200, description = "The user after the change.", body = UserBody),
        (status = 401, description = "Unauthenticated: no session, or it expired or ended.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Forbidden: the role lacks `users.manage`, or `owners.manage` for an owner, or an API key attempts to manage a non-member role; or CSRF Rejected: `Origin` is missing or not the public origin.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Not Found: no such user in the caller's organization.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 409, description = "Conflict: the change would leave the organization without an active owner.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 422, description = "Validation Failed. Codes: `display_name.invalid_length`, `display_name.control_characters`; or a field is unknown or of the wrong type.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn update_user(
    request_id: Option<Extension<RequestId>>,
    ctx: AuthContext,
    Path(raw_id): Path<String>,
    ApiJson(request): ApiJson<UpdateUser>,
) -> Result<Json<UserBody>, ApiError> {
    ctx.require(OrgPermission::UsersManage)?;
    let id = UserId::from_uuid(path_id(&raw_id)?);
    let mut tx = ctx.tenant_tx().await?;
    find_user(&mut tx, id).await?;
    let user = locked_user(&mut tx, id).await?;
    require_manage_role(&ctx, user.org_role)?;
    let new_role = request.org_role.map(org_role).unwrap_or(user.org_role);
    require_manage_role(&ctx, new_role)?;
    let display_name = match request.display_name {
        Some(name) => validate::name(&name).map_err(|reason| {
            ApiError::Validation(vec![invalid_field(
                "/display_name",
                "display_name",
                reason,
                "The name",
            )])
        })?,
        None => user.display_name.clone(),
    };
    if new_role != OrgRole::Owner {
        keep_an_owner(&mut tx, &user).await?;
    }
    repo::users::update(&mut tx, user.id, &display_name, new_role)
        .await?
        .ok_or(ApiError::NotFound)?;
    let memberships_removed = if new_role == OrgRole::Member {
        0
    } else {
        repo::memberships::delete_for_user(&mut tx, user.id).await?
    };
    let updated = user_body(&ctx, &mut tx, user.id).await?;
    tx.commit().await?;
    let role_changed = new_role != user.org_role;
    if role_changed || display_name != user.display_name {
        let event = if role_changed {
            "team.user.role_changed"
        } else {
            "team.user.display_name_changed"
        };
        tracing::info!(
            event,
            outcome = "success",
            organization_id = %ctx.organization_id,
            user_id = ctx.user_id().map(tracing::field::display),
            api_key_id = ctx.api_key_id().map(tracing::field::display),
            target_user_id = %user.id,
            from = role_changed.then_some(user.org_role.as_str()),
            to = role_changed.then_some(new_role.as_str()),
            memberships_removed,
            trace_id = trace_id(&request_id),
            "security event"
        );
    }
    Ok(Json(updated))
}

/// Replace a user's memberships.
///
/// The body is the complete new set: one role per business unit. Only `member` users have
/// memberships. Needs `users.manage`, and `owners.manage` for an owner. A unit outside the
/// caller's organization returns `404` after the caller's team permission is checked. A user
/// session must have permission to manage the target's role. An API key can change a member
/// user's memberships.
#[utoipa::path(
    put,
    path = "/v1/users/{user_id}/memberships",
    tag = "team",
    operation_id = "replaceUserMemberships",
    params(("user_id" = String, Path, format = "uuid", description = "The user's ID.")),
    request_body = Vec<MembershipBody>,
    responses(
        (status = 200, description = "The user with the new memberships.", body = UserBody),
        (status = 401, description = "Unauthenticated: no session, or it expired or ended.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Forbidden: the role lacks `users.manage`, or `owners.manage` for an owner, or an API key attempts to manage a non-member role; Enterprise Feature: `client_reviewer` in the Community Edition; or CSRF Rejected: `Origin` is missing or not the public origin.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Not Found: the user or a business unit is not in the caller's organization.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 422, description = "Validation Failed. Codes: `memberships.not_member` (an owner or admin), `memberships.duplicate_unit`, `memberships.archived_unit`, `memberships.client_reviewer_not_external`; or the body is not an array of memberships.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn replace_user_memberships(
    State(state): State<AppState>,
    request_id: Option<Extension<RequestId>>,
    ctx: AuthContext,
    Path(raw_id): Path<String>,
    ApiJson(request): ApiJson<Vec<MembershipBody>>,
) -> Result<Json<UserBody>, ApiError> {
    ctx.require(OrgPermission::UsersManage)?;
    let id = UserId::from_uuid(path_id(&raw_id)?);
    let mut tx = ctx.tenant_tx().await?;
    find_user(&mut tx, id).await?;
    resolve_memberships(&mut tx, &request).await?;
    let user = locked_user(&mut tx, id).await?;
    require_manage_role(&ctx, user.org_role)?;
    if user.org_role != OrgRole::Member {
        return Err(ApiError::Validation(vec![non_member_memberships("")]));
    }
    let memberships = resolve_memberships(&mut tx, &request).await?;
    memberships.check_edition(state.extensions.edition)?;
    let memberships = memberships
        .validate(user.org_role, state.extensions.edition, "")
        .map_err(ApiError::Validation)?;
    repo::memberships::replace_for_user(&mut tx, user.id, &memberships, state.clock.now()).await?;
    let updated = user_body(&ctx, &mut tx, user.id).await?;
    tx.commit().await?;
    tracing::info!(
        event = "team.user.memberships_changed",
        outcome = "success",
        organization_id = %ctx.organization_id,
        user_id = ctx.user_id().map(tracing::field::display),
        api_key_id = ctx.api_key_id().map(tracing::field::display),
        target_user_id = %user.id,
        memberships = memberships.len(),
        trace_id = trace_id(&request_id),
        "security event"
    );
    Ok(Json(updated))
}

/// Deactivate a user.
///
/// The user can no longer sign in, and every session of theirs ends before the response is
/// sent. Needs `users.manage`, and `owners.manage` for an owner. Nobody deactivates themselves,
/// and the last active owner stays. Only a user session can deactivate an owner or admin.
/// An API key can deactivate a member user.
#[utoipa::path(
    post,
    path = "/v1/users/{user_id}/deactivate",
    tag = "team",
    operation_id = "deactivateUser",
    params(("user_id" = String, Path, format = "uuid", description = "The user's ID.")),
    responses(
        (status = 200, description = "The deactivated user; their sessions have ended.", body = UserBody),
        (status = 401, description = "Unauthenticated: no session, or it expired or ended.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Forbidden: the role lacks `users.manage`, or `owners.manage` for an owner, or an API key attempts to manage a non-member role; or CSRF Rejected: `Origin` is missing or not the public origin.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Not Found: no such user in the caller's organization.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 409, description = "Conflict: the caller's own account, or the organization's last active owner.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn deactivate_user(
    request_id: Option<Extension<RequestId>>,
    ctx: AuthContext,
    Path(raw_id): Path<String>,
) -> Result<Json<UserBody>, ApiError> {
    ctx.require(OrgPermission::UsersManage)?;
    let id = UserId::from_uuid(path_id(&raw_id)?);
    let mut tx = ctx.tenant_tx().await?;
    find_user(&mut tx, id).await?;
    let user = locked_user(&mut tx, id).await?;
    require_manage_role(&ctx, user.org_role)?;
    if ctx.user_id() == Some(user.id) {
        return Err(ApiError::Conflict {
            detail: SELF_DEACTIVATION,
        });
    }
    keep_an_owner(&mut tx, &user).await?;
    repo::users::set_status(&mut tx, user.id, UserStatus::Deactivated).await?;
    let sessions_ended = repo::sessions::delete_for_user(&mut tx, user.id, None).await?;
    let updated = user_body(&ctx, &mut tx, user.id).await?;
    tx.commit().await?;
    tracing::info!(
        event = "team.user.deactivated",
        outcome = "success",
        organization_id = %ctx.organization_id,
        user_id = ctx.user_id().map(tracing::field::display),
        api_key_id = ctx.api_key_id().map(tracing::field::display),
        target_user_id = %user.id,
        sessions_ended,
        trace_id = trace_id(&request_id),
        "security event"
    );
    Ok(Json(updated))
}

/// Reactivate a user.
///
/// The user can sign in again with their password. Needs `users.manage`, and `owners.manage`
/// for an owner. Only a user session can reactivate an owner or admin. An API key can
/// reactivate a member user.
#[utoipa::path(
    post,
    path = "/v1/users/{user_id}/reactivate",
    tag = "team",
    operation_id = "reactivateUser",
    params(("user_id" = String, Path, format = "uuid", description = "The user's ID.")),
    responses(
        (status = 200, description = "The active user.", body = UserBody),
        (status = 401, description = "Unauthenticated: no session, or it expired or ended.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Forbidden: the role lacks `users.manage`, or `owners.manage` for an owner, or an API key attempts to manage a non-member role; or CSRF Rejected: `Origin` is missing or not the public origin.", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Not Found: no such user in the caller's organization.", body = ProblemDetails, content_type = "application/problem+json"),
    ),
)]
pub async fn reactivate_user(
    request_id: Option<Extension<RequestId>>,
    ctx: AuthContext,
    Path(raw_id): Path<String>,
) -> Result<Json<UserBody>, ApiError> {
    ctx.require(OrgPermission::UsersManage)?;
    let id = UserId::from_uuid(path_id(&raw_id)?);
    let mut tx = ctx.tenant_tx().await?;
    find_user(&mut tx, id).await?;
    let user = locked_user(&mut tx, id).await?;
    require_manage_role(&ctx, user.org_role)?;
    repo::users::set_status(&mut tx, user.id, UserStatus::Active).await?;
    let updated = user_body(&ctx, &mut tx, user.id).await?;
    tx.commit().await?;
    tracing::info!(
        event = "team.user.reactivated",
        outcome = "success",
        organization_id = %ctx.organization_id,
        user_id = ctx.user_id().map(tracing::field::display),
        api_key_id = ctx.api_key_id().map(tracing::field::display),
        target_user_id = %user.id,
        trace_id = trace_id(&request_id),
        "security event"
    );
    Ok(Json(updated))
}
