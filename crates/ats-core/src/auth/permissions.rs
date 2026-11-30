//! Permissions (spec §6.2) as they follow from an organization role.
//!
//! Owners and admins hold their organization permissions and every business unit permission in
//! every unit of their organization. A `member` holds only the organization-wide reads; their
//! unit permissions come from business unit memberships, which arrive with the role matrix.

use crate::auth::OrgRole;

/// An organization-wide permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OrgPermission {
    OrganizationRead,
    OrganizationManage,
    OwnersManage,
    UsersRead,
    UsersManage,
    BusinessUnitsManage,
    RolesRead,
    ApiKeysManage,
    LlmCredentialsManage,
}

/// A permission checked in one business unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitPermission {
    BusinessUnitRead,
    JobsRead,
    JobsManage,
    CandidatesRead,
    CandidatesManage,
    CandidatesPiiRead,
    InterviewsFeedbackWrite,
}

impl OrgPermission {
    pub const ALL: [Self; 9] = [
        Self::OrganizationRead,
        Self::OrganizationManage,
        Self::OwnersManage,
        Self::UsersRead,
        Self::UsersManage,
        Self::BusinessUnitsManage,
        Self::RolesRead,
        Self::ApiKeysManage,
        Self::LlmCredentialsManage,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::OrganizationRead => "organization.read",
            Self::OrganizationManage => "organization.manage",
            Self::OwnersManage => "owners.manage",
            Self::UsersRead => "users.read",
            Self::UsersManage => "users.manage",
            Self::BusinessUnitsManage => "business_units.manage",
            Self::RolesRead => "roles.read",
            Self::ApiKeysManage => "api_keys.manage",
            Self::LlmCredentialsManage => "llm_credentials.manage",
        }
    }

    /// The organization permissions a user with `role` holds.
    pub fn granted_to(role: OrgRole) -> Vec<Self> {
        Self::ALL
            .into_iter()
            .filter(|permission| match role {
                OrgRole::Owner => true,
                OrgRole::Admin => *permission != Self::OwnersManage,
                OrgRole::Member => matches!(
                    permission,
                    Self::OrganizationRead | Self::UsersRead | Self::RolesRead
                ),
            })
            .collect()
    }
}

impl UnitPermission {
    pub const ALL: [Self; 7] = [
        Self::BusinessUnitRead,
        Self::JobsRead,
        Self::JobsManage,
        Self::CandidatesRead,
        Self::CandidatesManage,
        Self::CandidatesPiiRead,
        Self::InterviewsFeedbackWrite,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::BusinessUnitRead => "business_unit.read",
            Self::JobsRead => "jobs.read",
            Self::JobsManage => "jobs.manage",
            Self::CandidatesRead => "candidates.read",
            Self::CandidatesManage => "candidates.manage",
            Self::CandidatesPiiRead => "candidates.pii.read",
            Self::InterviewsFeedbackWrite => "interviews.feedback.write",
        }
    }

    /// The permissions `role` grants in every unit of its organization: all of them for owners
    /// and admins, none for members (theirs come from memberships).
    pub fn granted_everywhere_to(role: OrgRole) -> Vec<Self> {
        match role {
            OrgRole::Owner | OrgRole::Admin => Self::ALL.to_vec(),
            OrgRole::Member => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owners_hold_everything_and_admins_everything_but_owners() {
        assert_eq!(OrgPermission::granted_to(OrgRole::Owner).len(), 9);
        let admin = OrgPermission::granted_to(OrgRole::Admin);
        assert_eq!(admin.len(), 8);
        assert!(!admin.contains(&OrgPermission::OwnersManage));
        assert_eq!(
            OrgPermission::granted_to(OrgRole::Member),
            [
                OrgPermission::OrganizationRead,
                OrgPermission::UsersRead,
                OrgPermission::RolesRead
            ]
        );
        assert_eq!(
            UnitPermission::granted_everywhere_to(OrgRole::Owner).len(),
            7
        );
        assert!(UnitPermission::granted_everywhere_to(OrgRole::Member).is_empty());
    }
}
