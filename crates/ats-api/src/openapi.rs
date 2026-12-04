//! The OpenAPI 3.1 document (spec §5.4).
//!
//! Routes are registered only through [`documented_routes`], which takes `utoipa-axum`
//! `routes!(handler)` items: each one adds the handler to the router and its `#[utoipa::path]`
//! operation to the document in the same step, so a route cannot be served without appearing in
//! the document. [`to_json`] renders the document canonically: sorted keys, two-space
//! indentation, a trailing newline, and nothing taken from the environment, the clock, or the
//! build. `ats-api openapi` prints it, `GET /openapi.json` serves it, and a test compares it with
//! the committed `openapi/openapi.json`.

use std::sync::OnceLock;

use axum::Router;
use axum::http::HeaderValue;
use axum::http::header::CONTENT_TYPE;
use axum::middleware;
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use utoipa::OpenApi;
use utoipa::openapi::path::Operation;
use utoipa::openapi::{ContentBuilder, Ref, ResponseBuilder};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::app::AppState;
use crate::error::{PROBLEM_JSON, ProblemDetails};
use crate::health;
use crate::routes::{
    ai_audit_logs, api_keys, audit_logs, auth, business_units, candidates, countries, files,
    invitations, llm_credentials, organization, password_reset, portal, roles, users,
};

/// The fixed parts of the document. The version is the API contract's version, written here by
/// hand, so that a build never changes the document by itself.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Talvoro API",
        version = "0.1.0",
        description = "The Talvoro HTTP API. Every error response is RFC 7807 Problem Details \
                       (`application/problem+json`).",
        license(name = "AGPL-3.0-only", identifier = "AGPL-3.0-only"),
    ),
    components(schemas(ProblemDetails)),
    tags(
        (name = "health", description = "Liveness and readiness probes."),
        (name = "meta", description = "The API's own description."),
        (name = "files", description = "File downloads through signed URLs."),
        (name = "auth", description = "Sign-in, sign-out, and the signed-in user."),
        (name = "countries", description = "Country reference data: packs, regional defaults, tax ID kinds, and privacy profiles."),
        (name = "organization", description = "The caller's organization."),
        (name = "business-units", description = "Business units: subsidiaries, country offices, and external clients."),
        (name = "candidates", description = "Candidate records of a business unit, with retention dates from the effective privacy profile."),
        (name = "roles", description = "The built-in roles and the role matrix."),
        (name = "team", description = "Invitations, users, roles, and business unit memberships."),
        (name = "portal", description = "The candidate privacy portal: sign-in by magic link, the candidate's overview, and consent with receipts."),
        (name = "privacy", description = "The compliance audit trail, the hash-chained AI audit log, and the privacy registers."),
        (name = "llm-credentials", description = "The organization's own LLM provider configuration and key (bring your own key)."),
        (name = "api-keys", description = "API keys: organization credentials with one grant, sent as `Authorization: Bearer`."),
    ),
)]
struct ApiDoc;

/// Every route the API serves, each with its operation in the document.
fn documented_routes(origin_state: Option<&AppState>) -> OpenApiRouter<AppState> {
    // These routes are public or resolve a different kind of credential, such as a
    // privacy portal session. Their unsafe methods always need the public origin.
    let other_routes = OpenApiRouter::new()
        .routes(routes!(health::healthz))
        .routes(routes!(health::readyz))
        .routes(routes!(openapi_json))
        .routes(routes!(files::download_file))
        .routes(routes!(auth::create_session))
        .routes(routes!(auth::delete_current_session))
        .routes(routes!(password_reset::request_password_reset))
        .routes(routes!(password_reset::confirm_password_reset))
        .routes(routes!(countries::list_countries))
        .routes(routes!(countries::get_country_privacy_profile))
        .routes(routes!(invitations::look_up_invitation))
        .routes(routes!(invitations::accept_invitation))
        .routes(routes!(portal::request_portal_link))
        .routes(routes!(portal::create_portal_session))
        .routes(routes!(portal::delete_current_portal_session))
        .routes(routes!(portal::get_portal_me))
        .routes(routes!(portal::put_portal_consent))
        .routes(routes!(portal::get_portal_consent_receipt));

    // Every route in this group resolves an AuthContext and can accept a Bearer
    // principal. The handler still checks the limits of that principal's grant.
    let key_routes = OpenApiRouter::new()
        .routes(routes!(auth::get_me))
        .routes(routes!(password_reset::change_password))
        .routes(routes!(
            organization::get_organization,
            organization::update_organization
        ))
        .routes(routes!(
            business_units::list_business_units,
            business_units::create_business_unit
        ))
        .routes(routes!(
            business_units::get_business_unit,
            business_units::update_business_unit
        ))
        .routes(routes!(business_units::archive_business_unit))
        .routes(routes!(business_units::unarchive_business_unit))
        .routes(routes!(business_units::list_business_unit_members))
        .routes(routes!(
            candidates::list_candidates,
            candidates::create_candidate
        ))
        .routes(routes!(
            candidates::get_candidate,
            candidates::update_candidate
        ))
        .routes(routes!(roles::get_roles))
        .routes(routes!(
            invitations::list_invitations,
            invitations::create_invitation
        ))
        .routes(routes!(invitations::resend_invitation))
        .routes(routes!(invitations::revoke_invitation))
        .routes(routes!(users::list_users))
        .routes(routes!(users::update_user))
        .routes(routes!(users::replace_user_memberships))
        .routes(routes!(users::deactivate_user))
        .routes(routes!(users::reactivate_user))
        .routes(routes!(audit_logs::list_audit_logs))
        .routes(routes!(ai_audit_logs::list_ai_audit_logs))
        .routes(routes!(ai_audit_logs::verify_ai_audit_logs))
        .routes(routes!(
            llm_credentials::get_llm_credentials,
            llm_credentials::put_llm_credentials,
            llm_credentials::delete_llm_credentials
        ))
        .routes(routes!(api_keys::list_api_keys, api_keys::create_api_key))
        .routes(routes!(api_keys::revoke_api_key));

    let with_origin = |routes: OpenApiRouter<AppState>, accepts_key| match origin_state {
        Some(state) => routes.route_layer(middleware::from_fn_with_state(
            (state.clone(), accepts_key),
            crate::auth::csrf::require_origin,
        )),
        None => routes,
    };
    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(with_origin(other_routes, false))
        .merge(with_origin(key_routes, true))
}

/// The API's routes, before state and the cross-cutting layers.
pub fn routes() -> Router<AppState> {
    documented_routes(None).split_for_parts().0
}

/// The API's routes with the origin check appropriate to each credential group.
pub(crate) fn routes_with_origin(state: &AppState) -> Router<AppState> {
    documented_routes(Some(state)).split_for_parts().0
}

/// The OpenAPI document of [`routes`].
pub fn document() -> utoipa::openapi::OpenApi {
    let (_, mut document) = documented_routes(None).split_for_parts();
    for item in document.paths.paths.values_mut() {
        for operation in [
            &mut item.get,
            &mut item.put,
            &mut item.post,
            &mut item.delete,
            &mut item.options,
            &mut item.head,
            &mut item.patch,
            &mut item.trace,
        ]
        .into_iter()
        .flatten()
        {
            add_internal_error(operation);
        }
    }
    document
}

/// Any handler can fail unexpectedly (a panic becomes a `500`), so every operation lists the
/// `500` Problem Details response. Operations list their other error responses themselves.
fn add_internal_error(operation: &mut Operation) {
    operation
        .responses
        .responses
        .entry("500".to_owned())
        .or_insert_with(|| {
            ResponseBuilder::new()
                .description("Internal Error: the server could not complete the request.")
                .content(
                    PROBLEM_JSON,
                    ContentBuilder::new()
                        .schema(Some(Ref::from_schema_name("ProblemDetails")))
                        .build(),
                )
                .build()
                .into()
        });
}

/// The document as canonical JSON: keys sorted at every level, a trailing newline.
pub fn to_json() -> String {
    let value = serde_json::to_value(document()).expect("the OpenAPI document always serializes");
    let mut text =
        serde_json::to_string_pretty(&sorted(value)).expect("a JSON value always serializes");
    text.push('\n');
    text
}

/// Rebuilds every object with its keys in sorted order, whatever map type `serde_json` uses.
fn sorted(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<_> = map.into_iter().collect();
            entries.sort_by(|(a, _), (b, _)| a.cmp(b));
            Value::Object(entries.into_iter().map(|(k, v)| (k, sorted(v))).collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

/// This OpenAPI document.
///
/// The same bytes as `ats-api openapi` prints and the committed `openapi/openapi.json`.
#[utoipa::path(
    get,
    path = "/openapi.json",
    tag = "meta",
    operation_id = "getOpenApiDocument",
    responses(
        (status = 200, description = "This OpenAPI 3.1 document.", body = Object, content_type = "application/json"),
    ),
)]
pub async fn openapi_json() -> Response {
    static DOCUMENT: OnceLock<String> = OnceLock::new();
    let body: &'static str = DOCUMENT.get_or_init(to_json);
    (
        [(CONTENT_TYPE, HeaderValue::from_static("application/json"))],
        body,
    )
        .into_response()
}
