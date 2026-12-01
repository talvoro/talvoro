//! Generated organizations with random business units, users, roles, and memberships, inserted
//! directly in system scope. Shared by the tenant isolation and permission matrix properties.

use std::collections::{BTreeMap, BTreeSet};

use ats_core::auth::OrgRole;
use ats_core::auth::permissions::BusinessUnitRole;
use ats_core::ids::{BusinessUnitId, OrganizationId, UserId};
use ats_core::testing;
use proptest::prelude::*;
use sqlx::PgPool;

#[derive(Debug, Clone)]
pub struct UnitSpec {
    pub archived: bool,
    pub external: bool,
}

#[derive(Debug, Clone)]
pub struct UserSpec {
    pub role: OrgRole,
    /// (unit index, role), for members only. Indices wrap around the tenant's units.
    pub memberships: Vec<(usize, BusinessUnitRole)>,
}

#[derive(Debug, Clone)]
pub struct TenantSpec {
    pub units: Vec<UnitSpec>,
    pub users: Vec<UserSpec>,
}

pub fn org_role() -> impl Strategy<Value = OrgRole> {
    prop::sample::select(OrgRole::ALL.to_vec())
}

pub fn unit_role() -> impl Strategy<Value = BusinessUnitRole> {
    prop::sample::select(BusinessUnitRole::ALL.to_vec())
}

pub fn tenant() -> impl Strategy<Value = TenantSpec> {
    (
        prop::collection::vec((any::<bool>(), any::<bool>()), 1..=3),
        prop::collection::vec(
            (
                org_role(),
                prop::collection::vec((0usize..3, unit_role()), 0..=3),
            ),
            1..=4,
        ),
    )
        .prop_map(|(units, users)| TenantSpec {
            units: units
                .into_iter()
                .enumerate()
                // The first unit stays active: an organization always has one.
                .map(|(i, (archived, external))| UnitSpec {
                    archived: archived && i > 0,
                    external,
                })
                .collect(),
            users: users
                .into_iter()
                .map(|(role, memberships)| UserSpec { role, memberships })
                .collect(),
        })
}

#[derive(Debug, Clone)]
pub struct Unit {
    pub id: BusinessUnitId,
    pub archived: bool,
    pub external: bool,
}

#[derive(Debug, Clone)]
pub struct User {
    pub id: UserId,
    pub email: String,
    pub role: OrgRole,
    pub memberships: BTreeMap<BusinessUnitId, BusinessUnitRole>,
}

#[derive(Debug, Clone)]
pub struct Tenant {
    pub id: OrganizationId,
    pub slug: String,
    pub units: Vec<Unit>,
    pub users: Vec<User>,
}

impl Tenant {
    /// Every ID of this organization a response could carry.
    pub fn ids(&self) -> BTreeSet<String> {
        let mut ids = BTreeSet::from([self.id.to_string()]);
        ids.extend(self.units.iter().map(|unit| unit.id.to_string()));
        ids.extend(self.users.iter().map(|user| user.id.to_string()));
        ids
    }
}

/// Inserts one generated organization.
pub async fn create(pool: &PgPool, spec: &TenantSpec) -> Tenant {
    let slug = format!("w-{}", uuid::Uuid::new_v4().simple());
    let (id, first) = testing::create_organization(pool, &slug).await;
    let mut units = Vec::new();
    for (i, unit) in spec.units.iter().enumerate() {
        let unit_id = if i == 0 {
            first
        } else {
            testing::create_business_unit(pool, id, &format!("unit {i}")).await
        };
        testing::set_business_unit_state(pool, unit_id, unit.archived, unit.external).await;
        units.push(Unit {
            id: unit_id,
            archived: unit.archived,
            external: unit.external,
        });
    }
    let mut users = Vec::new();
    for spec in &spec.users {
        let email = format!("{}@example.com", uuid::Uuid::new_v4().simple());
        let user_id = testing::insert_user(pool, id, &email, spec.role, None).await;
        let mut memberships = BTreeMap::new();
        if spec.role == OrgRole::Member {
            for &(index, role) in &spec.memberships {
                let unit = &units[index % units.len()];
                // `client_reviewer` exists only in external-client units.
                let role = if role == BusinessUnitRole::ClientReviewer && !unit.external {
                    BusinessUnitRole::Interviewer
                } else {
                    role
                };
                if memberships.contains_key(&unit.id) {
                    continue;
                }
                testing::insert_membership(pool, id, user_id, unit.id, role).await;
                memberships.insert(unit.id, role);
            }
        }
        users.push(User {
            id: user_id,
            email,
            role: spec.role,
            memberships,
        });
    }
    Tenant {
        id,
        slug,
        units,
        users,
    }
}
