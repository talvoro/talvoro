//! Requests with an API key (spec §7.1, §7.7).

use axum::body::Body;
use axum::http::Request;
use serde_json::Value;

use super::{ORIGIN, PEER, from_peer};

/// A request with `Authorization: Bearer <key>`, no cookie, an `Origin` only when `origin` is
/// set, a fixed socket peer, and an optional JSON body.
pub fn key_request(
    method: &str,
    uri: &str,
    key: &str,
    body: Option<&Value>,
    origin: bool,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(axum::http::Method::from_bytes(method.as_bytes()).expect("a method"))
        .uri(uri)
        .header("authorization", format!("Bearer {key}"));
    if origin {
        builder = builder.header("origin", ORIGIN);
    }
    let request = match body {
        Some(body) => builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    from_peer(request, PEER)
}
