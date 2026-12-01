//! ATS-001 S6 AC 9: `GET /v1/business-units/{id}/members` (spec §7.6) lists the unit's owners,
//! admins, and members with their access; `404` for a unit of another organization, `403` for a
//! unit the caller cannot read; `masked_fields` is always empty in the Community build.

mod common;

use ats_core::auth::permissions::BusinessUnitRole;
use ats_core::auth::{OrgRole, UserStatus};
use ats_core::testing;
use serde_json::{Value, json};

use common::AuthApp;
use common::team::{assert_problem, org};

fn members(response: &common::TestResponse) -> Vec<Value> {
    assert_eq!(response.status, 200, "{}", response.text);
    response.json()["members"].as_array().unwrap().clone()
}

#[tokio::test]
async fn the_directory_lists_who_can_act_in_the_unit() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme").await;
    let other = org(&app, "other").await;
    let second = testing::create_business_unit(&app.pool, acme.id, "Second").await;
    let user =
        |email: &'static str, role| testing::insert_user(&app.pool, acme.id, email, role, None);
    let admin = user("admin@example.com", OrgRole::Admin).await;
    let recruiter = user("rec@example.com", OrgRole::Member).await;
    let elsewhere = user("else@example.com", OrgRole::Member).await;
    let gone = user("gone@example.com", OrgRole::Member).await;
    let unassigned = user("none@example.com", OrgRole::Member).await;
    for (member, unit, role) in [
        (recruiter, acme.unit, BusinessUnitRole::Recruiter),
        (elsewhere, second, BusinessUnitRole::Interviewer),
        (gone, acme.unit, BusinessUnitRole::HiringManager),
    ] {
        testing::insert_membership(&app.pool, acme.id, member, unit, role).await;
    }
    testing::set_user_status(&app.pool, gone, UserStatus::Deactivated).await;
    let _ = unassigned;

    let uri = format!("/v1/business-units/{}/members", acme.unit);
    let listed = members(&common::call(&app.router, "GET", &uri, &acme.owner_token, None).await);
    let mut by_access: Vec<(String, String)> = listed
        .iter()
        .map(|m| {
            (
                m["user_id"].as_str().unwrap().to_owned(),
                m["access"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    by_access.sort();
    let mut expected = vec![
        (acme.owner.to_string(), "organization".to_owned()),
        (admin.to_string(), "organization".to_owned()),
        (recruiter.to_string(), "recruiter".to_owned()),
    ];
    expected.sort();
    assert_eq!(by_access, expected, "{listed:?}");
    for member in &listed {
        assert_eq!(member["masked_fields"], json!([]), "{member}");
        assert!(member["email"].is_string() && member["display_name"].is_string());
    }
    let rec = listed
        .iter()
        .find(|m| m["user_id"] == recruiter.to_string())
        .unwrap();
    assert_eq!(rec["email"], "rec@example.com");
    assert_eq!(rec["display_name"], "Test User");

    // The recruiter reads their own unit's directory; the other unit is forbidden.
    let token = common::session_for(&app.pool, acme.id, recruiter).await;
    assert_eq!(
        members(&common::call(&app.router, "GET", &uri, &token, None).await).len(),
        3
    );
    let forbidden = common::call(
        &app.router,
        "GET",
        &format!("/v1/business-units/{second}/members"),
        &token,
        None,
    )
    .await;
    assert_problem(&forbidden, 403, "forbidden");

    // A unit of another organization is not found, even for an owner.
    let foreign = common::call(
        &app.router,
        "GET",
        &format!("/v1/business-units/{}/members", other.unit),
        &acme.owner_token,
        None,
    )
    .await;
    assert_problem(&foreign, 404, "not-found");
    assert!(!foreign.text.contains(&other.owner.to_string()));
}
