//! What the invitation and user routes share (spec §5.4, §7.5, §9.1): membership bodies, and
//! the checks of a requested set of memberships.
//!
//! Every route checks in the same order, so that a request never learns more than its caller may:
//!
//! 1. every ID in the path and the body is resolved in the caller's organization: an ID of
//!    another organization, or none at all, is `404 not-found`, whatever the caller's role;
//! 2. the permission (`403 forbidden`);
//! 3. the edition: a role the build does not grant (`client_reviewer` in the Community build)
//!    is `403 enterprise-feature`;
//! 4. validation (`422 validation-failed`);
//! 5. the organization's invariants (`409 conflict`).

use std::collections::BTreeMap;

use ats_core::auth::OrgRole;
use ats_core::auth::permissions::{BusinessUnitRole, NotGrantable, OrgPermission};
use ats_core::extensions::Edition;
use ats_core::ids::BusinessUnitId;
use ats_core::repo;
use ats_core::repo::business_units::BusinessUnit;
use ats_core::tenancy::TenantTx;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::AuthContext;
use crate::error::{ApiError, FieldError};
use crate::routes::auth::BusinessUnitRoleName;
use crate::routes::roles::{unit_role, unit_role_name};

/// After checking `users.manage`, applies the operation rules for the current or requested
/// organization role of the user or invitation (spec §6.2).
pub(super) fn require_manage_role(ctx: &AuthContext, role: OrgRole) -> Result<(), ApiError> {
    if role != OrgRole::Member && ctx.api_key_id().is_some() {
        return Err(ApiError::Forbidden);
    }
    if role == OrgRole::Owner {
        ctx.require(OrgPermission::OwnersManage)?;
    }
    Ok(())
}

pub(super) fn non_member_memberships(pointer: &str) -> FieldError {
    FieldError::with_code(
        pointer,
        "memberships.not_member",
        "Owners and admins act in every business unit and have no memberships.",
    )
}

/// One business unit role in one unit.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MembershipBody {
    #[schema(value_type = String, format = "uuid")]
    pub business_unit_id: Uuid,
    /// `client_reviewer` is Enterprise only, and only in an external-client unit, where the
    /// Enterprise build masks the PII it reads.
    pub role: BusinessUnitRoleName,
}

/// Memberships as the API shows them, by unit ID.
pub fn membership_bodies(
    memberships: &BTreeMap<BusinessUnitId, BusinessUnitRole>,
) -> Vec<MembershipBody> {
    memberships
        .iter()
        .map(|(unit, role)| MembershipBody {
            business_unit_id: unit.as_uuid(),
            role: unit_role_name(*role),
        })
        .collect()
}

/// Requested memberships whose units all belong to the caller's organization.
pub struct ResolvedMemberships {
    /// In request order, with each unit as stored.
    items: Vec<(BusinessUnit, BusinessUnitRole)>,
}

/// Step 1: loads the unit of every requested membership in the caller's organization. A unit
/// of another organization, or an unknown one, is `404`.
pub async fn resolve_memberships(
    tx: &mut TenantTx,
    requested: &[MembershipBody],
) -> Result<ResolvedMemberships, ApiError> {
    let mut items = Vec::with_capacity(requested.len());
    for membership in requested {
        let unit =
            repo::business_units::get(tx, BusinessUnitId::from_uuid(membership.business_unit_id))
                .await?
                .ok_or(ApiError::NotFound)?;
        items.push((unit, unit_role(membership.role)));
    }
    Ok(ResolvedMemberships { items })
}

impl ResolvedMemberships {
    /// Step 3: every requested role must be one `edition` grants (spec §9.1, see
    /// [`BusinessUnitRole::grantable_in`]). A role refused only because of its unit is left to
    /// step 4.
    pub fn check_edition(&self, edition: Edition) -> Result<(), ApiError> {
        let enterprise_only = self.items.iter().any(|(unit, role)| {
            role.grantable_in(edition, unit.is_external_client) == Err(NotGrantable::EnterpriseOnly)
        });
        if enterprise_only {
            Err(ApiError::EnterpriseFeature)
        } else {
            Ok(())
        }
    }

    /// Step 4: only `member` users have memberships, one per unit, never in an archived unit,
    /// and each with a role `edition` grants in that unit: `client_reviewer` only in an
    /// external-client unit ([`BusinessUnitRole::grantable_in`]). `pointer` is the JSON Pointer
    /// of the membership array in the request body.
    pub fn validate(
        self,
        org_role: OrgRole,
        edition: Edition,
        pointer: &str,
    ) -> Result<BTreeMap<BusinessUnitId, BusinessUnitRole>, Vec<FieldError>> {
        let mut errors = Vec::new();
        if org_role != OrgRole::Member && !self.items.is_empty() {
            return Err(vec![non_member_memberships(pointer)]);
        }
        let mut memberships = BTreeMap::new();
        for (index, (unit, role)) in self.items.into_iter().enumerate() {
            let at = format!("{pointer}/{index}");
            if memberships.contains_key(&unit.id) {
                errors.push(FieldError::with_code(
                    format!("{at}/business_unit_id"),
                    "memberships.duplicate_unit",
                    "A person has one role per business unit; this unit is listed twice.",
                ));
                continue;
            }
            if unit.is_archived() {
                errors.push(FieldError::with_code(
                    format!("{at}/business_unit_id"),
                    "memberships.archived_unit",
                    "The business unit is archived and takes no new memberships.",
                ));
            }
            if role.grantable_in(edition, unit.is_external_client)
                == Err(NotGrantable::NotExternalClient)
            {
                errors.push(FieldError::with_code(
                    format!("{at}/role"),
                    "memberships.client_reviewer_not_external",
                    "Client reviewers exist only in external-client business units.",
                ));
            }
            memberships.insert(unit.id, role);
        }
        if errors.is_empty() {
            Ok(memberships)
        } else {
            Err(errors)
        }
    }
}

/// A `validation-failed` error for one field, with the stable code `<field>.<reason>`.
pub fn invalid_field(
    pointer: &str,
    field: &str,
    reason: ats_core::auth::validate::Invalid,
    message: &str,
) -> FieldError {
    FieldError::with_code(
        pointer,
        format!("{field}.{}", reason.code()),
        format!("{message} {reason}."),
    )
}

/// A path ID that is not a UUID names nothing: `404`, like an ID of another organization.
pub fn path_id(raw: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw).map_err(|_| ApiError::NotFound)
}
