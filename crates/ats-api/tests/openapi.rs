//! The OpenAPI document: content, determinism, serving, drift, and route coverage (spec §5.4).

mod common;

use std::process::Command;

use ats_api::app::{self, LayerConfig};
use ats_api::openapi;
use axum::body::Body;
use axum::http::{Method, Request};
use serde_json::Value;

const PROBLEM_DETAILS_REF: &str = "#/components/schemas/ProblemDetails";
const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

fn document() -> Value {
    serde_json::from_str(&openapi::to_json()).expect("the document is JSON")
}

/// Every `(path, method, operation)` in the document.
fn operations(doc: &Value) -> Vec<(String, String, Value)> {
    let mut found = Vec::new();
    for (path, item) in doc["paths"].as_object().expect("paths") {
        for method in METHODS {
            if let Some(operation) = item.get(method) {
                found.push((path.clone(), method.to_owned(), operation.clone()));
            }
        }
    }
    found
}

#[test]
fn the_document_is_openapi_3_1_with_the_health_routes_and_the_problem_details_schema() {
    let doc = document();

    assert!(
        doc["openapi"]
            .as_str()
            .is_some_and(|v| v.starts_with("3.1.")),
        "{}",
        doc["openapi"]
    );
    assert!(doc["info"]["title"].is_string());
    assert!(doc["info"]["version"].is_string());
    assert!(doc["paths"]["/healthz"]["get"].is_object());
    assert!(doc["paths"]["/readyz"]["get"].is_object());
    assert!(doc["paths"]["/openapi.json"]["get"].is_object());
    let schema = &doc["components"]["schemas"]["ProblemDetails"];
    assert!(schema.is_object(), "no ProblemDetails schema");
    let mut required: Vec<&str> = schema["required"]
        .as_array()
        .expect("required")
        .iter()
        .map(|v| v.as_str().expect("string"))
        .collect();
    required.sort_unstable();
    assert_eq!(required, ["detail", "status", "title", "type"]);
    for member in ["instance", "trace_id", "errors", "checks"] {
        assert!(
            schema["properties"][member].is_object(),
            "ProblemDetails lacks {member}"
        );
    }
}

#[test]
fn every_operation_lists_its_error_responses_with_the_problem_details_schema() {
    let doc = document();
    let operations = operations(&doc);
    assert!(!operations.is_empty());

    for (path, method, operation) in operations {
        let responses = operation["responses"].as_object().expect("responses");
        let errors: Vec<_> = responses
            .iter()
            .filter(|(status, _)| status.starts_with('4') || status.starts_with('5'))
            .collect();
        assert!(
            errors.iter().any(|(status, _)| *status == "500"),
            "{method} {path} does not list 500"
        );
        for (status, response) in errors {
            let content = response["content"].as_object().expect("content");
            assert_eq!(
                content.keys().collect::<Vec<_>>(),
                ["application/problem+json"],
                "{method} {path} {status}"
            );
            assert_eq!(
                content["application/problem+json"]["schema"]["$ref"], PROBLEM_DETAILS_REF,
                "{method} {path} {status}"
            );
        }
    }
}

#[test]
fn readyz_documents_its_503() {
    let doc = document();
    let response = &doc["paths"]["/readyz"]["get"]["responses"]["503"];
    assert_eq!(
        response["content"]["application/problem+json"]["schema"]["$ref"],
        PROBLEM_DETAILS_REF
    );
}

#[test]
fn rendering_is_byte_identical_and_carries_nothing_from_the_environment() {
    let first = openapi::to_json();
    let second = openapi::to_json();

    assert_eq!(first, second);
    assert!(first.ends_with("}\n"), "no trailing newline");
    assert!(!first.ends_with("\n\n"));
    let doc: Value = serde_json::from_str(&first).expect("JSON");
    assert!(
        doc.get("servers").is_none(),
        "servers come from a deployment"
    );
    // Keys are sorted at every level, so the bytes never depend on map insertion order.
    assert_eq!(first, canonical(&doc));
}

fn canonical(value: &Value) -> String {
    fn sort(value: &Value) -> Value {
        match value {
            Value::Object(map) => {
                let mut keys: Vec<_> = map.keys().collect();
                keys.sort();
                Value::Object(
                    keys.into_iter()
                        .map(|k| (k.clone(), sort(&map[k])))
                        .collect(),
                )
            }
            Value::Array(items) => Value::Array(items.iter().map(sort).collect()),
            other => other.clone(),
        }
    }
    let mut text = serde_json::to_string_pretty(&sort(value)).expect("serialize");
    text.push('\n');
    text
}

#[test]
fn the_openapi_command_prints_the_document_without_any_configuration() {
    // No DATABASE_URL, no other variable: the command must not load configuration or a pool.
    let output = Command::new(env!("CARGO_BIN_EXE_ats-api"))
        .env_clear()
        .arg("openapi")
        .output()
        .expect("run ats-api openapi");

    assert!(
        output.status.success(),
        "exit {:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).expect("utf-8"),
        openapi::to_json()
    );
}

#[tokio::test]
async fn get_openapi_json_serves_the_same_document() {
    let router = app::router(
        common::state(common::unreachable_pool()),
        LayerConfig::default(),
    );

    let response = common::get(&router, "/openapi.json").await;

    assert_eq!(response.status, 200, "{}", response.text);
    assert_eq!(response.content_type(), "application/json");
    assert_eq!(response.text, openapi::to_json());
}

#[cfg(not(feature = "enterprise"))]
#[test]
fn the_committed_document_is_up_to_date() {
    let committed = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../openapi/openapi.json"
    ))
    .unwrap_or_default();

    if committed != openapi::to_json() {
        panic!("run \"cargo run -p ats-api -- openapi > openapi/openapi.json\"");
    }
}

#[tokio::test]
async fn every_documented_operation_is_served() {
    let router = app::router(
        common::state(common::unreachable_pool()),
        LayerConfig::default(),
    );
    let doc = document();

    for (path, method, _) in operations(&doc) {
        let uri = concrete_path(&path);
        let method = Method::from_bytes(method.to_uppercase().as_bytes()).expect("method");
        let request = Request::builder()
            .method(method.clone())
            .uri(&uri)
            .body(Body::empty())
            .expect("request");

        let response = common::send(&router, request).await;

        assert_ne!(
            response.status, 404,
            "{method} {path} is documented but not served"
        );
        assert_ne!(
            response.status, 405,
            "{method} {path} is documented but not served"
        );
    }
}

/// Fills every `{parameter}` with a placeholder segment.
fn concrete_path(template: &str) -> String {
    template
        .split('/')
        .map(|segment| {
            if segment.starts_with('{') && segment.ends_with('}') {
                "x"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[tokio::test]
async fn unknown_routes_and_methods_still_get_problem_details() {
    let router = app::router(
        common::state(common::unreachable_pool()),
        LayerConfig::default(),
    );

    common::get(&router, "/nope").await.assert_problem(
        "urn:talvoro:problem:not-found",
        "Not Found",
        404,
        "/nope",
    );
    let request = Request::post("/openapi.json")
        .body(Body::empty())
        .expect("request");
    common::send(&router, request).await.assert_problem(
        "urn:talvoro:problem:method-not-allowed",
        "Method Not Allowed",
        405,
        "/openapi.json",
    );
}
