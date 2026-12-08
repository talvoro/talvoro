//! The tenant switches that end every case of the operation property (ATS-001 S4 AC 5).
//!
//! Each case runs on a router and pool of its own, and its generated requests all come from
//! one caller. So a route that kept an earlier caller's tenant scope (on a pooled connection,
//! in router state, or in a `static`) would only show when callers of different organizations
//! take turns on the same router and pool. That is what this pass does: owners of two
//! organizations of the case take every step of [`SWITCH_STEPS`] in turn, on their own
//! organization's data, so every documented write runs once for each organization right after
//! the other organization ran it.
//!
//! After each request:
//! - the answer has the expected status and, where it names an organization, the caller's own
//!   ID, name and slug (names are tracked across renames);
//! - no answer contains an ID of another organization, or an ID the other owner's steps created;
//! - every organization's stored name and slug are the expected ones, so a rename persisted and
//!   reached no other organization;
//! - the row the step created or changed is stored under the caller's organization, read in
//!   system scope;
//! - no row of another organization changed (the digest of every tenant table).
//!
//! A database-free test checks that every documented write is a step or an explicit exclusion
//! ([`SWITCH_EXCLUSIONS`]), so a later slice cannot add a write without extending the pass.

use std::collections::{BTreeMap, BTreeSet};

use ats_core::auth::password::{ITERATIONS, MEMORY_KIB, PARALLELISM, hash_with_params};
use ats_core::email::RecordingEmailSender;
use ats_core::ids::{BusinessUnitId, UserId};
use ats_core::testing::TenantDigest;
use serde_json::{Value, json};

use super::operations::{assert_others_unchanged, documented_operations, next_peer};
use crate::common::world::Tenant;
use crate::common::{self, AuthApp, TestResponse};

/// The steps of the pass, in order: one documented operation each, its path as documented. A
/// step's request fills the path's parameters from what the caller's earlier steps created.
pub const SWITCH_STEPS: [(&str, &str); 41] = [
    ("get", "/v1/organization"),
    ("patch", "/v1/organization"),
    ("get", "/v1/me"),
    ("post", "/v1/business-units"),
    ("patch", "/v1/business-units/{business_unit_id}"),
    ("post", "/v1/business-units/{business_unit_id}/archive"),
    ("post", "/v1/business-units/{business_unit_id}/unarchive"),
    ("post", "/v1/business-units/{business_unit_id}/candidates"),
    (
        "patch",
        "/v1/business-units/{business_unit_id}/candidates/{candidate_id}",
    ),
    (
        "post",
        "/v1/business-units/{business_unit_id}/candidates/{candidate_id}/export",
    ),
    ("post", "/v1/business-units/{business_unit_id}/jobs"),
    (
        "patch",
        "/v1/business-units/{business_unit_id}/jobs/{job_id}",
    ),
    (
        "put",
        "/v1/business-units/{business_unit_id}/jobs/{job_id}/openings",
    ),
    ("post", "/v1/invitations"),
    ("post", "/v1/invitations/{invitation_id}/resend"),
    ("delete", "/v1/invitations/{invitation_id}"),
    ("post", "/v1/invitations/lookup"),
    ("post", "/v1/invitations/accept"),
    ("patch", "/v1/users/{user_id}"),
    ("put", "/v1/users/{user_id}/memberships"),
    ("post", "/v1/users/{user_id}/deactivate"),
    ("post", "/v1/users/{user_id}/reactivate"),
    ("post", "/v1/api-keys"),
    ("delete", "/v1/api-keys/{api_key_id}"),
    ("put", "/v1/llm-credentials"),
    ("delete", "/v1/llm-credentials"),
    ("post", "/v1/ai-audit-logs/verify"),
    ("post", "/v1/portal/links"),
    ("post", "/v1/portal/sessions"),
    ("put", "/v1/portal/consents/{purpose}"),
    ("post", "/v1/portal/requests"),
    ("post", "/v1/portal/erasure"),
    ("delete", "/v1/portal/sessions/current"),
    (
        "post",
        "/v1/business-units/{business_unit_id}/privacy-requests/{id}/resolve",
    ),
    (
        "post",
        "/v1/business-units/{business_unit_id}/candidates/{candidate_id}/erasure",
    ),
    ("post", "/v1/me/password"),
    ("post", "/v1/auth/password-reset"),
    ("post", "/v1/auth/password-reset/confirm"),
    ("post", "/v1/auth/sessions"),
    // With the session the sign-in set.
    ("get", "/v1/me"),
    ("delete", "/v1/auth/sessions/current"),
];

/// Documented write operations the pass leaves out, with a one-line reason each. Every write of
/// the document is a step today.
pub const SWITCH_EXCLUSIONS: &[(&str, &str, &str)] = &[];

/// The owner's passwords: at sign-up, after the change, and after the reset.
const PASSWORDS: [&str; 3] = [
    "a long switch password",
    "a long changed password",
    "a long reset password",
];

/// One owner of the pass and what its steps created.
struct Caller {
    /// The organization's index in the case.
    index: usize,
    owner: UserId,
    owner_email: String,
    /// The staff session the next staff step uses.
    token: String,
    unit: Option<String>,
    candidate: Option<String>,
    candidate_email: String,
    job: Option<String>,
    opening: Option<String>,
    api_key: Option<String>,
    invitation: Option<String>,
    invitation_token: Option<String>,
    invitee: Option<String>,
    invitee_email: String,
    link_token: Option<String>,
    portal_token: Option<String>,
    notice: Option<(u64, String)>,
    request: Option<String>,
    model: String,
    /// Every ID this owner's steps created or were given.
    created: BTreeSet<String>,
}

/// How a step's request authenticates.
enum Auth {
    Staff,
    Portal,
    Public,
}

/// One organization's expected name and slug.
type Names = BTreeMap<String, (String, String)>;

/// Every organization's stored `(name, slug)`, by ID, read in system scope.
async fn stored_names(pool: &sqlx::PgPool) -> Names {
    ats_core::testing::snapshot(pool, "organizations")
        .await
        .into_iter()
        .map(|row| {
            let row: Value = serde_json::from_str(&row).unwrap();
            (
                row["id"].as_str().unwrap().to_owned(),
                (
                    row["name"].as_str().unwrap().to_owned(),
                    row["slug"].as_str().unwrap().to_owned(),
                ),
            )
        })
        .collect()
}

/// The organizations of the rows of `table` whose `column` is `value`, read in system scope.
async fn stored_organizations(
    pool: &sqlx::PgPool,
    table: &str,
    column: &str,
    value: &str,
) -> Vec<String> {
    ats_core::testing::snapshot(pool, table)
        .await
        .into_iter()
        .map(|row| serde_json::from_str::<Value>(&row).unwrap())
        .filter(|row| row[column].as_str() == Some(value))
        .map(|row| row["organization_id"].as_str().unwrap().to_owned())
        .collect()
}

/// The token of the last message sent to `to` with a link to `path`.
fn mailed_token(email: &RecordingEmailSender, to: &str, path: &str) -> String {
    let sent = email.sent();
    let message = sent
        .iter()
        .rev()
        .find(|sent| {
            sent.email
                .to()
                .iter()
                .any(|mailbox| mailbox.address() == to)
        })
        .unwrap_or_else(|| panic!("no message to {to}"));
    common::team::link_token(message.email.text_body(), path)
}

impl Caller {
    /// The unit the caller's steps created.
    fn unit(&self) -> String {
        Self::id(&self.unit, "unit")
    }

    fn id(value: &Option<String>, what: &str) -> String {
        value
            .clone()
            .unwrap_or_else(|| panic!("no {what} from an earlier step"))
    }

    /// `path` with its parameters filled in.
    fn uri(&self, path: &str) -> String {
        let mut uri = path.to_owned();
        let values = [
            ("{business_unit_id}", &self.unit, "unit"),
            ("{candidate_id}", &self.candidate, "candidate"),
            ("{job_id}", &self.job, "job"),
            ("{api_key_id}", &self.api_key, "API key"),
            ("{invitation_id}", &self.invitation, "invitation"),
            ("{user_id}", &self.invitee, "invitee"),
            ("{id}", &self.request, "privacy request"),
        ];
        for (parameter, value, what) in values {
            if uri.contains(parameter) {
                uri = uri.replace(parameter, &Self::id(value, what));
            }
        }
        uri.replace("{purpose}", "ai_scoring")
    }
}

/// Runs the tenant switches of one case: the owners of `pair` take turns on `app`.
pub async fn run_tenant_switches(
    app: &AuthApp,
    digest: &TenantDigest,
    email: &RecordingEmailSender,
    tenants: &[Tenant],
    pair: [usize; 2],
    n: u32,
) {
    let hash = hash_with_params(PASSWORDS[0], MEMORY_KIB, ITERATIONS, PARALLELISM);
    let mut callers = Vec::new();
    for index in pair {
        let tenant = &tenants[index];
        let owner_email = format!("switch-{n}-{index}@example.com");
        let owner = ats_core::testing::insert_user(
            &app.pool,
            tenant.id,
            &owner_email,
            ats_core::auth::OrgRole::Owner,
            Some(&hash),
        )
        .await;
        let token = common::session_for(&app.pool, tenant.id, owner).await;
        callers.push(Caller {
            index,
            owner,
            owner_email,
            token,
            unit: None,
            candidate: None,
            candidate_email: format!("switch-candidate-{n}-{index}@example.com"),
            job: None,
            opening: None,
            api_key: None,
            invitation: None,
            invitation_token: None,
            invitee: None,
            invitee_email: format!("switch-invitee-{n}-{index}@example.com"),
            link_token: None,
            portal_token: None,
            notice: None,
            request: None,
            model: format!("switch-model-{n}-{index}"),
            created: BTreeSet::from([owner.to_string()]),
        });
    }
    // The names the main pass left (it renames the caller's organization).
    let mut names = stored_names(&app.pool).await;
    let mut before = digest.read(&app.pool).await;
    let mut switches = 0;
    for (step, &(method, path)) in SWITCH_STEPS.iter().enumerate() {
        for turn in 0..callers.len() {
            let (own_callers, other_callers) = callers.split_at_mut(turn);
            let (caller, rest) = other_callers.split_first_mut().unwrap();
            let other_created: BTreeSet<String> = own_callers
                .iter()
                .chain(rest.iter())
                .flat_map(|other| other.created.iter().cloned())
                .collect();
            let after = switch(
                app,
                email,
                tenants,
                caller,
                &mut names,
                (step, method, path),
                &other_created,
                n,
            )
            .await;
            let after_digest = digest.read(&app.pool).await;
            let what = format!(
                "switch step {step}: {} {path} as an owner of organization {}",
                method.to_uppercase(),
                tenants[caller.index].id
            );
            assert_others_unchanged(&before, &after_digest, &tenants[caller.index], &what);
            assert_eq!(after, names, "stored names and slugs: {what}");
            before = after_digest;
            switches += 1;
        }
    }
    assert_eq!(switches, 2 * SWITCH_STEPS.len());
}

/// One step of one owner: sends its request, checks the answer and the stored rows, and
/// records what it created. Returns every organization's stored name and slug afterwards.
#[allow(clippy::too_many_arguments)]
async fn switch(
    app: &AuthApp,
    email: &RecordingEmailSender,
    tenants: &[Tenant],
    caller: &mut Caller,
    names: &mut Names,
    (step, method, path): (usize, &str, &str),
    other_created: &BTreeSet<String>,
    n: u32,
) -> Names {
    let own = &tenants[caller.index];
    let own_id = own.id.to_string();
    let slug = names[&own_id].1.clone();
    let (auth, body, status): (Auth, Option<Value>, u16) = match (method, path) {
        ("get", "/v1/organization") | ("get", "/v1/me") => (Auth::Staff, None, 200),
        ("patch", "/v1/organization") => {
            let name = format!("Switched {n} {}", caller.index);
            names.get_mut(&own_id).unwrap().0 = name.clone();
            (Auth::Staff, Some(json!({ "name": name })), 200)
        }
        ("post", "/v1/business-units") => (
            Auth::Staff,
            Some(json!({ "name": format!("Switch {n} {}", caller.index), "country_code": "US" })),
            201,
        ),
        ("patch", "/v1/business-units/{business_unit_id}") => (
            Auth::Staff,
            Some(json!({ "name": format!("Switched unit {n} {}", caller.index) })),
            200,
        ),
        ("post", "/v1/business-units/{business_unit_id}/archive")
        | ("post", "/v1/business-units/{business_unit_id}/unarchive")
        | ("post", "/v1/business-units/{business_unit_id}/candidates/{candidate_id}/export")
        | ("post", "/v1/invitations/{invitation_id}/resend")
        | ("post", "/v1/users/{user_id}/deactivate")
        | ("post", "/v1/users/{user_id}/reactivate")
        | ("post", "/v1/ai-audit-logs/verify") => (Auth::Staff, None, 200),
        ("delete", "/v1/api-keys/{api_key_id}")
        | ("delete", "/v1/invitations/{invitation_id}")
        | ("delete", "/v1/llm-credentials")
        | ("delete", "/v1/auth/sessions/current") => (Auth::Staff, None, 204),
        ("post", "/v1/business-units/{business_unit_id}/candidates") => (
            Auth::Staff,
            Some(json!({
                "full_name": "Switch Candidate",
                "email": caller.candidate_email,
                "country_code": "US",
            })),
            201,
        ),
        ("patch", "/v1/business-units/{business_unit_id}/candidates/{candidate_id}") => (
            Auth::Staff,
            Some(json!({ "full_name": "Switched Candidate" })),
            200,
        ),
        ("post", "/v1/business-units/{business_unit_id}/jobs") => (
            Auth::Staff,
            Some(json!({ "title": "Switch job", "location_country_code": "US" })),
            201,
        ),
        ("patch", "/v1/business-units/{business_unit_id}/jobs/{job_id}") => {
            (Auth::Staff, Some(json!({ "title": "Switched job" })), 200)
        }
        ("put", "/v1/business-units/{business_unit_id}/jobs/{job_id}/openings") => (
            Auth::Staff,
            Some(json!([{ "id": Caller::id(&caller.opening, "opening") }, {}])),
            200,
        ),
        ("post", "/v1/invitations") => (
            Auth::Staff,
            Some(json!({
                "email": format!("switch-invited-{n}-{}@example.com", caller.index),
                "org_role": "member",
                "memberships": [{ "business_unit_id": caller.unit(), "role": "recruiter" }],
            })),
            201,
        ),
        ("post", "/v1/invitations/lookup") => {
            // An invitation of the caller's organization, stored as the invitation API does.
            let (invitation, token) = ats_core::testing::insert_invitation(
                &app.pool,
                own.id,
                caller.owner,
                &caller.invitee_email,
                ats_core::auth::OrgRole::Member,
                &[(
                    own.units[0].id,
                    ats_core::auth::permissions::BusinessUnitRole::Recruiter,
                )],
                common::start_time(),
            )
            .await;
            caller.created.insert(invitation.to_string());
            caller.invitation_token = Some(token.expose().to_owned());
            (Auth::Public, Some(json!({ "token": token.expose() })), 200)
        }
        ("post", "/v1/invitations/accept") => (
            Auth::Public,
            Some(json!({
                "token": Caller::id(&caller.invitation_token, "invitation token"),
                "display_name": "Switch Invitee",
                "password": "a long invitee password",
            })),
            200,
        ),
        ("patch", "/v1/users/{user_id}") => (
            Auth::Staff,
            Some(json!({ "display_name": "Switched Invitee" })),
            200,
        ),
        ("put", "/v1/users/{user_id}/memberships") => (
            Auth::Staff,
            Some(json!([{ "business_unit_id": caller.unit(), "role": "recruiter" }])),
            200,
        ),
        ("post", "/v1/api-keys") => (
            Auth::Staff,
            Some(json!({
                "name": "Tenant switch key",
                "grant": { "role": "recruiter", "business_unit_id": caller.unit() }
            })),
            201,
        ),
        ("put", "/v1/llm-credentials") => (
            Auth::Staff,
            Some(json!({
                "provider": "anthropic",
                "model": caller.model,
                "api_key": format!("sk-switch-{n}"),
            })),
            200,
        ),
        ("post", "/v1/portal/links") => (
            Auth::Public,
            Some(json!({ "organization_slug": slug, "email": caller.candidate_email })),
            202,
        ),
        ("post", "/v1/portal/sessions") => (
            Auth::Public,
            Some(json!({ "token": Caller::id(&caller.link_token, "portal link token") })),
            200,
        ),
        ("put", "/v1/portal/consents/{purpose}") => {
            let (version, sha256) = caller.notice.clone().expect("an ai_scoring notice");
            (
                Auth::Portal,
                Some(json!({
                    "action": "grant",
                    "notice_version": version,
                    "notice_sha256": sha256,
                })),
                200,
            )
        }
        ("post", "/v1/portal/requests") => (
            Auth::Portal,
            Some(json!({ "kind": "dispute", "message": "Please check my data." })),
            201,
        ),
        ("post", "/v1/portal/erasure") => (Auth::Portal, Some(json!({ "confirm": true })), 200),
        ("delete", "/v1/portal/sessions/current") => (Auth::Portal, None, 204),
        ("post", "/v1/business-units/{business_unit_id}/privacy-requests/{id}/resolve") => (
            Auth::Staff,
            Some(json!({ "resolution": "confirmed", "response": "Reviewed." })),
            200,
        ),
        ("post", "/v1/business-units/{business_unit_id}/candidates/{candidate_id}/erasure") => {
            // Seed another candidate so the staff request creates its own erasure receipt.
            let unit = BusinessUnitId::from_uuid(caller.unit().parse().expect("a unit UUID"));
            let candidate = ats_core::testing::insert_candidate(
                &app.pool,
                own.id,
                unit,
                caller.owner,
                "Switch Staff Erasure Candidate",
                &format!("switch-staff-erasure-{n}-{}@example.com", caller.index),
                common::start_time(),
            )
            .await
            .to_string();
            caller.created.insert(candidate.clone());
            caller.candidate = Some(candidate);
            (Auth::Staff, Some(json!({ "confirm": true })), 200)
        }
        ("post", "/v1/me/password") => (
            Auth::Staff,
            Some(json!({
                "current_password": PASSWORDS[0],
                "new_password": PASSWORDS[1],
            })),
            204,
        ),
        ("post", "/v1/auth/password-reset") => (
            Auth::Public,
            Some(json!({ "organization_slug": slug, "email": caller.owner_email })),
            202,
        ),
        ("post", "/v1/auth/password-reset/confirm") => {
            // A reset token of the caller's organization, stored as the reset request does.
            let token = ats_core::testing::insert_password_reset(
                &app.pool,
                own.id,
                caller.owner,
                common::start_time(),
            )
            .await;
            (
                Auth::Public,
                Some(json!({ "token": token.expose(), "new_password": PASSWORDS[2] })),
                204,
            )
        }
        ("post", "/v1/auth/sessions") => (
            Auth::Public,
            Some(json!({
                "organization_slug": slug,
                "email": caller.owner_email,
                "password": PASSWORDS[2],
            })),
            200,
        ),
        _ => panic!("no switch request for {method} {path}"),
    };

    let uri = caller.uri(path);
    let peer = next_peer();
    let method_name = method.to_uppercase();
    let request = match auth {
        Auth::Staff => {
            common::session_request(&method_name, &uri, Some(&caller.token), body.as_ref())
        }
        Auth::Public => common::session_request(&method_name, &uri, None, body.as_ref()),
        Auth::Portal => common::portal::portal_request(
            &method_name,
            &uri,
            caller.portal_token.as_deref(),
            body.as_ref(),
            &peer,
        ),
    };
    let response = common::send(&app.router, common::from_peer(request, &peer)).await;
    // Link, reset and invitation messages finish in the background.
    app.background.idle().await;
    let diagnostic = if path == "/v1/api-keys" && response.status == 201 {
        "[creation response redacted]"
    } else {
        &response.text
    };
    let what = format!(
        "switch step {step}: {method_name} {uri} as an owner of organization {own_id}: {} {}",
        response.status, diagnostic
    );
    assert_eq!(response.status.as_u16(), status, "{what}");
    let json = if response.text.is_empty() {
        Value::Null
    } else {
        response.json()
    };
    let (name, slug) = names[&own_id].clone();
    let organization_is_own = |organization: &Value| {
        assert_eq!(organization["id"], own_id.as_str(), "{what}");
        assert_eq!(organization["name"], name.as_str(), "{what}");
        assert_eq!(organization["slug"], slug.as_str(), "{what}");
    };
    // The row this step created or changed, if it names one: `(table, column, value)`.
    let mut stored: Option<(&str, &str, String)> = None;
    // A deletion may leave no row.
    let mut may_be_gone = false;
    match (method, path) {
        ("post", "/v1/api-keys") => {
            let key = &json["api_key"];
            let id = key["id"].as_str().expect("an API key ID").to_owned();
            assert_eq!(key["grant"]["business_unit_id"], caller.unit(), "{what}");
            caller.created.insert(id.clone());
            caller.api_key = Some(id.clone());
            stored = Some(("api_keys", "id", id));
        }
        ("delete", "/v1/api-keys/{api_key_id}") => {
            stored = Some(("api_keys", "id", Caller::id(&caller.api_key, "API key")));
        }
        ("get", "/v1/organization") | ("patch", "/v1/organization") => organization_is_own(&json),
        ("get", "/v1/me") => {
            assert_eq!(json["user"]["id"], caller.owner.to_string(), "{what}");
            organization_is_own(&json["organization"]);
        }
        ("post", "/v1/business-units") => {
            let id = json["id"].as_str().expect("a unit ID").to_owned();
            caller.created.insert(id.clone());
            caller.unit = Some(id);
            stored = Some(("business_units", "id", caller.unit()));
        }
        ("patch", "/v1/business-units/{business_unit_id}")
        | ("post", "/v1/business-units/{business_unit_id}/archive")
        | ("post", "/v1/business-units/{business_unit_id}/unarchive") => {
            assert_eq!(json["id"], caller.unit().as_str(), "{what}");
            stored = Some(("business_units", "id", caller.unit()));
        }
        ("post", "/v1/business-units/{business_unit_id}/candidates") => {
            let id = json["id"].as_str().expect("a candidate ID").to_owned();
            assert_eq!(json["business_unit_id"], caller.unit().as_str(), "{what}");
            caller.created.insert(id.clone());
            caller.candidate = Some(id.clone());
            stored = Some(("candidates", "id", id));
        }
        ("patch", "/v1/business-units/{business_unit_id}/candidates/{candidate_id}")
        | ("post", "/v1/business-units/{business_unit_id}/candidates/{candidate_id}/export") => {
            let candidate = Caller::id(&caller.candidate, "candidate");
            let body = if method == "patch" {
                &json
            } else {
                &json["candidate"]
            };
            assert_eq!(body["id"], candidate.as_str(), "{what}");
            stored = Some(("candidates", "id", candidate));
        }
        ("post", "/v1/business-units/{business_unit_id}/jobs") => {
            let id = json["id"].as_str().expect("a job ID").to_owned();
            let opening = json["openings"][0]["id"]
                .as_str()
                .expect("an opening ID")
                .to_owned();
            caller.created.insert(id.clone());
            caller.created.insert(opening.clone());
            caller.job = Some(id);
            caller.opening = Some(opening);
            stored = Some(("jobs", "id", Caller::id(&caller.job, "job")));
        }
        ("patch", "/v1/business-units/{business_unit_id}/jobs/{job_id}") => {
            let job = Caller::id(&caller.job, "job");
            assert_eq!(json["id"], job.as_str(), "{what}");
            assert_eq!(json["business_unit_id"], caller.unit().as_str(), "{what}");
            stored = Some(("jobs", "id", job));
        }
        ("put", "/v1/business-units/{business_unit_id}/jobs/{job_id}/openings") => {
            let job = Caller::id(&caller.job, "job");
            assert_eq!(json["id"], job.as_str(), "{what}");
            for opening in json["openings"].as_array().expect("openings") {
                caller
                    .created
                    .insert(opening["id"].as_str().unwrap().to_owned());
            }
            stored = Some(("job_openings", "job_id", job));
        }
        ("post", "/v1/invitations") => {
            let id = json["id"].as_str().expect("an invitation ID").to_owned();
            caller.created.insert(id.clone());
            caller.invitation = Some(id.clone());
            stored = Some(("invitations", "id", id));
        }
        ("post", "/v1/invitations/{invitation_id}/resend") => {
            let invitation = Caller::id(&caller.invitation, "invitation");
            assert_eq!(json["id"], invitation.as_str(), "{what}");
            stored = Some(("invitations", "id", invitation));
        }
        ("delete", "/v1/invitations/{invitation_id}") => {
            may_be_gone = true;
            stored = Some((
                "invitations",
                "id",
                Caller::id(&caller.invitation, "invitation"),
            ));
        }
        ("post", "/v1/invitations/lookup") => {
            assert_eq!(json["organization_name"], name.as_str(), "{what}");
            assert_eq!(json["organization_slug"], slug.as_str(), "{what}");
        }
        ("post", "/v1/invitations/accept") => {
            organization_is_own(&json["organization"]);
            let id = json["user"]["id"].as_str().expect("a user ID").to_owned();
            caller.created.insert(id.clone());
            caller.invitee = Some(id.clone());
            stored = Some(("users", "id", id));
        }
        ("patch", "/v1/users/{user_id}")
        | ("post", "/v1/users/{user_id}/deactivate")
        | ("post", "/v1/users/{user_id}/reactivate") => {
            let invitee = Caller::id(&caller.invitee, "invitee");
            assert_eq!(json["id"], invitee.as_str(), "{what}");
            stored = Some(("users", "id", invitee));
        }
        ("put", "/v1/users/{user_id}/memberships") => {
            let invitee = Caller::id(&caller.invitee, "invitee");
            assert_eq!(json["id"], invitee.as_str(), "{what}");
            stored = Some(("business_unit_memberships", "user_id", invitee));
        }
        ("put", "/v1/llm-credentials") => {
            assert_eq!(json["model"], caller.model.as_str(), "{what}");
            stored = Some(("llm_credentials", "model", caller.model.clone()));
        }
        ("delete", "/v1/llm-credentials") => {
            may_be_gone = true;
            stored = Some(("llm_credentials", "model", caller.model.clone()));
        }
        ("post", "/v1/ai-audit-logs/verify") => {}
        ("post", "/v1/portal/links") => {
            let candidate = Caller::id(&caller.candidate, "candidate");
            caller.link_token = Some(mailed_token(
                email,
                &caller.candidate_email,
                &common::portal::open_path(&slug),
            ));
            stored = Some(("portal_links", "candidate_id", candidate));
        }
        ("post", "/v1/portal/sessions") => {
            let candidate = Caller::id(&caller.candidate, "candidate");
            assert_eq!(
                json["candidate"]["email"],
                caller.candidate_email.as_str(),
                "{what}"
            );
            assert_eq!(
                json["controller"]["organization_name"],
                name.as_str(),
                "{what}"
            );
            let notice = &json["notices"]["ai_scoring"];
            caller.notice = Some((
                notice["version"].as_u64().expect("a notice version"),
                notice["sha256"].as_str().expect("a notice hash").to_owned(),
            ));
            caller.portal_token = Some(response.portal_cookie());
            stored = Some(("portal_sessions", "candidate_id", candidate));
        }
        ("put", "/v1/portal/consents/{purpose}") => {
            stored = Some((
                "privacy_consents",
                "candidate_id",
                Caller::id(&caller.candidate, "candidate"),
            ));
        }
        ("post", "/v1/portal/requests") => {
            let id = json["id"].as_str().expect("a request ID").to_owned();
            assert_eq!(
                json["candidate_id"],
                Caller::id(&caller.candidate, "candidate").as_str(),
                "{what}"
            );
            assert_eq!(json["business_unit_id"], caller.unit().as_str(), "{what}");
            caller.created.insert(id.clone());
            caller.request = Some(id.clone());
            stored = Some(("privacy_requests", "id", id));
        }
        ("delete", "/v1/portal/sessions/current") => {
            may_be_gone = true;
            stored = Some((
                "portal_sessions",
                "candidate_id",
                Caller::id(&caller.candidate, "candidate"),
            ));
        }
        ("post", "/v1/business-units/{business_unit_id}/privacy-requests/{id}/resolve") => {
            let request = Caller::id(&caller.request, "privacy request");
            assert_eq!(json["id"], request.as_str(), "{what}");
            stored = Some(("privacy_requests", "id", request));
        }
        ("post", "/v1/portal/erasure")
        | ("post", "/v1/business-units/{business_unit_id}/candidates/{candidate_id}/erasure") => {
            let id = json["request_id"].as_str().expect("an erasure request ID");
            assert_eq!(json["status"], "scheduled", "{what}");
            caller.created.insert(id.to_owned());
            stored = Some(("privacy_requests", "id", id.to_owned()));
        }
        ("post", "/v1/me/password") | ("post", "/v1/auth/password-reset/confirm") => {
            stored = Some(("users", "id", caller.owner.to_string()));
        }
        ("post", "/v1/auth/password-reset") => {
            stored = Some(("password_reset_tokens", "user_id", caller.owner.to_string()));
        }
        ("post", "/v1/auth/sessions") => {
            assert_eq!(json["user"]["id"], caller.owner.to_string(), "{what}");
            organization_is_own(&json["organization"]);
            caller.token = response.session_cookie();
            stored = Some(("sessions", "user_id", caller.owner.to_string()));
        }
        ("delete", "/v1/auth/sessions/current") => {
            may_be_gone = true;
            stored = Some(("sessions", "user_id", caller.owner.to_string()));
        }
        _ => unreachable!(),
    }
    let mut others: BTreeSet<String> = tenants
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != caller.index)
        .flat_map(|(_, tenant)| tenant.ids())
        .collect();
    others.extend(other_created.iter().cloned());
    assert_no_foreign_id(&response, &others, &what);
    if let Some((table, column, value)) = stored {
        let organizations = stored_organizations(&app.pool, table, column, &value).await;
        assert!(
            may_be_gone || !organizations.is_empty(),
            "no {table} row with {column} {value}: {what}"
        );
        for organization in organizations {
            assert_eq!(
                organization, own_id,
                "a {table} row with {column} {value} is stored under another organization: {what}"
            );
        }
    }
    stored_names(&app.pool).await
}

/// No response text contains one of `others`.
fn assert_no_foreign_id(response: &TestResponse, others: &BTreeSet<String>, what: &str) {
    for id in others {
        assert!(
            !response.text.contains(id.as_str()),
            "another organization's ID {id}: {what}"
        );
    }
}

/// The documented writes (every method but `GET`) that are neither in `steps` nor in
/// `excluded`.
fn uncovered_writes(
    steps: &[(&str, &str)],
    excluded: &[(&str, &str, &str)],
) -> Vec<(String, String)> {
    documented_operations()
        .into_iter()
        .filter(|(method, path)| {
            *method != "get"
                && !steps.iter().any(|step| step == &(*method, path.as_str()))
                && !excluded
                    .iter()
                    .any(|&(m, p, _)| m == *method && p == path.as_str())
        })
        .map(|(method, path)| (method.to_owned(), path))
        .collect()
}

/// Every documented write is a step of the tenant switches or an explicit exclusion with a
/// one-line reason, never both; every step and exclusion is a documented operation.
#[test]
fn the_tenant_switches_take_every_documented_write() {
    let missing = uncovered_writes(&SWITCH_STEPS, SWITCH_EXCLUSIONS);
    assert!(
        missing.is_empty(),
        "documented writes neither in the tenant switches nor excluded: {missing:?}"
    );
    let documented = documented_operations();
    for &(method, path, reason) in SWITCH_EXCLUSIONS {
        assert!(
            !reason.trim().is_empty() && !reason.contains('\n'),
            "{method} {path}: a one-line reason"
        );
        assert!(
            !SWITCH_STEPS.contains(&(method, path)),
            "{method} {path} is a step and an exclusion"
        );
    }
    for (method, path) in SWITCH_STEPS.iter().copied().chain(
        SWITCH_EXCLUSIONS
            .iter()
            .map(|&(method, path, _)| (method, path)),
    ) {
        assert!(
            documented.iter().any(|(m, p)| *m == method && p == path),
            "{method} {path} is not a documented operation"
        );
    }
}

/// The check names a write as soon as the pass leaves it out: each write step in turn.
#[test]
fn the_write_check_names_a_dropped_step() {
    for (index, &(method, path)) in SWITCH_STEPS.iter().enumerate() {
        if method == "get" {
            continue;
        }
        let mut steps = SWITCH_STEPS.to_vec();
        steps.remove(index);
        assert_eq!(
            uncovered_writes(&steps, SWITCH_EXCLUSIONS),
            vec![(method.to_owned(), path.to_owned())],
            "without step {index}"
        );
    }
}
