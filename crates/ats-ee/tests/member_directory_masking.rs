//! ATS-001 S10 AC 4, spec §7.6 and §9.1 in the Enterprise build: on
//! `GET /v1/business-units/{business_unit_id}/members`, a `client_reviewer` of an external-client
//! unit sees every name shortened to the given name and the last name's initial and no email,
//! with `masked_fields` listing `email`; the owners, admins, and recruiters of the same unit
//! see every value. The unmasked values appear in no response body the reviewer receives and in
//! no log line.
//!
//! Alone in its binary: `tracing` caches each callsite's interest process-wide, so a capturing
//! subscriber must not race other tests. The test runs on one thread.
#![cfg(feature = "enterprise")]

mod common;

use std::io::Write;
use std::sync::{Arc, Mutex};

use ats_core::auth::OrgRole;
use ats_core::auth::permissions::BusinessUnitRole;
use ats_core::testing;
use serde_json::{Value, json};

use common::{EnterpriseApp, Response};

/// Captures formatted log output.
#[derive(Clone, Default)]
struct CapturedLogs(Arc<Mutex<Vec<u8>>>);

impl CapturedLogs {
    fn contents(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for CapturedLogs {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLogs {
    type Writer = CapturedLogs;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// The people of the unit: email, organization role, unit role, full name, and the name a
/// client reviewer sees.
const PEOPLE: [(&str, OrgRole, Option<BusinessUnitRole>, &str, &str); 4] = [
    (
        "owner@example.com",
        OrgRole::Owner,
        None,
        "Olivia Quintanilha",
        "Olivia Q.",
    ),
    (
        "admin.person@example.com",
        OrgRole::Admin,
        None,
        "Bruno Maria Vasconcelos",
        "Bruno V.",
    ),
    (
        "recruiter.person@example.com",
        OrgRole::Member,
        Some(BusinessUnitRole::Recruiter),
        "Rita Zanetti",
        "Rita Z.",
    ),
    (
        "client.person@example.com",
        OrgRole::Member,
        Some(BusinessUnitRole::ClientReviewer),
        "Carla Albuquerque",
        "Carla A.",
    ),
];

/// The surnames and middle names that a shortened name drops.
const DROPPED: [&str; 5] = [
    "Quintanilha",
    "Maria",
    "Vasconcelos",
    "Zanetti",
    "Albuquerque",
];

fn members(response: &Response) -> Vec<Value> {
    assert_eq!(response.status, 200, "{}", response.text);
    response.json["members"].as_array().unwrap().clone()
}

#[tokio::test]
async fn a_client_reviewer_sees_shortened_names_and_no_emails_and_logs_carry_neither() {
    let logs = CapturedLogs::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(logs.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let app = EnterpriseApp::new().await;
    let unit = testing::create_business_unit(&app.pool, app.organization, "Client").await;
    testing::set_business_unit_state(&app.pool, unit, false, true).await;
    let mut sessions = Vec::new();
    for (email, org_role, unit_role, full_name, _) in PEOPLE {
        let (user, session) = if org_role == OrgRole::Owner {
            (app.owner, app.owner_session.clone())
        } else {
            app.user(email, org_role).await
        };
        if let Some(role) = unit_role {
            testing::insert_membership(&app.pool, app.organization, user, unit, role).await;
        }
        let renamed = app
            .send(
                "PATCH",
                &format!("/v1/users/{user}"),
                Some(&app.owner_session),
                json!({ "display_name": full_name }),
            )
            .await;
        assert_eq!(renamed.status, 200, "{}", renamed.text);
        sessions.push((user, session));
    }
    let uri = format!("/v1/business-units/{unit}/members");

    // The owner, the admin, and the recruiter see every value, nothing masked.
    for (_, session) in &sessions[..3] {
        let listed = members(&app.send("GET", &uri, Some(session), Value::Null).await);
        assert_eq!(listed.len(), PEOPLE.len());
        for (email, _, _, full_name, _) in PEOPLE {
            let member = listed.iter().find(|m| m["email"] == email).unwrap();
            assert_eq!(member["display_name"], full_name, "{member}");
            assert_eq!(member["masked_fields"], json!([]), "{member}");
        }
    }

    // The client reviewer sees each person's shortened name, no email, and `masked_fields`.
    let (_, reviewer_session) = &sessions[3];
    let response = app
        .send("GET", &uri, Some(reviewer_session), Value::Null)
        .await;
    let listed = members(&response);
    assert_eq!(listed.len(), PEOPLE.len());
    for ((user, _), (_, _, _, _, shortened)) in sessions.iter().zip(PEOPLE) {
        let member = listed
            .iter()
            .find(|m| m["user_id"] == user.to_string())
            .unwrap();
        assert_eq!(member["display_name"], shortened, "{member}");
        assert_eq!(member["email"], Value::Null, "{member}");
        assert_eq!(member["masked_fields"], json!(["email"]), "{member}");
    }
    for (email, _, _, _, _) in PEOPLE {
        assert!(!response.text.contains(email), "{}", response.text);
        assert!(!response.text.contains("@example.com"), "{}", response.text);
    }
    for dropped in DROPPED {
        assert!(!response.text.contains(dropped), "{}", response.text);
    }

    // No log line of the whole test carries an email or a name.
    let logs = logs.contents();
    assert!(
        logs.contains("request"),
        "the subscriber captured the requests: {logs}"
    );
    for (email, _, _, full_name, _) in PEOPLE {
        assert!(!logs.contains(email), "{logs}");
        assert!(!logs.contains(full_name), "{logs}");
    }
    for dropped in DROPPED {
        assert!(!logs.contains(dropped), "{logs}");
    }
    app.pool.close().await;
}
