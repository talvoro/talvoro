//! Enterprise enforces the same API key grants as Community.
#![cfg(feature = "enterprise")]

mod common;

use ats_core::testing;
use serde_json::json;

use common::{EnterpriseApp, assert_problem};

#[tokio::test]
async fn enterprise_rejects_unsupported_key_grants_at_creation() {
    let app = EnterpriseApp::new().await;
    testing::set_business_unit_state(&app.pool, app.unit, false, true).await;
    for role in ["client_reviewer", "owner", "member", "unknown"] {
        let response = app.send(
            "POST", "/v1/api-keys", Some(&app.owner_session),
            json!({ "name": "Unsupported", "grant": { "role": role, "business_unit_id": app.unit } }),
        ).await;
        assert_eq!(response.status, 422, "{role}");
        assert_problem(&response, 422, "validation-failed");
    }
    assert!(testing::snapshot(&app.pool, "api_keys").await.is_empty());

    for grant in [
        json!({ "role": "admin", "business_unit_id": app.unit }),
        json!({ "role": "recruiter" }),
    ] {
        let response = app
            .send(
                "POST",
                "/v1/api-keys",
                Some(&app.owner_session),
                json!({ "name": "Invalid pairing", "grant": grant }),
            )
            .await;
        assert_problem(&response, 422, "validation-failed");
    }
    assert!(testing::snapshot(&app.pool, "api_keys").await.is_empty());
}
