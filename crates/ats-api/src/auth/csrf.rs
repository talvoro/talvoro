//! The `Origin` check (spec §7.1, ADR 0003 §3).
//!
//! Every `POST`, `PUT`, `PATCH`, and `DELETE` that does not carry a Bearer key, signed in or not,
//! must carry exactly one `Origin` header equal to `PUBLIC_ORIGIN`; otherwise it gets
//! `403 csrf-rejected` before its handler runs. This covers the public sign-in route, so login
//! CSRF is blocked too. A request that a Bearer API key **actually authenticates**, and that
//! carries no Talvoro cookie, holds no ambient credential and skips the check (ADR 0003 §3): a
//! mere `Authorization: Bearer …` header, a key that does not authenticate, or a key sent with a
//! session or portal cookie still needs the `Origin`. The key's principal is kept in the
//! request's extensions, so the handler's `AuthContext` does not look it up again. The layer
//! wraps matched routes only and checks only methods a route serves (every route is in the
//! OpenAPI document), so an unknown route is still `404` and a wrong method `405`.

use std::collections::HashSet;
use std::sync::OnceLock;

use axum::extract::{MatchedPath, Request, State};
use axum::http::header::{AUTHORIZATION, ORIGIN};
use axum::http::{HeaderMap, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use ats_core::auth::api_keys::ApiKeyPrincipal;

use crate::app::AppState;
use crate::auth::portal::PORTAL_COOKIE;
use crate::auth::{AuthenticatedKey, authenticate_bearer, cookie_named, has_session_cookie};
use crate::error::ApiError;

/// Rejects an unsafe request that no Bearer key authenticates and whose `Origin` is not
/// `PUBLIC_ORIGIN`.
pub async fn require_origin(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let unsafe_method = matches!(
        *request.method(),
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );
    if unsafe_method && serves(&request) {
        let key = match authenticated_key(request.headers(), &state).await {
            Ok(key) => key,
            Err(err) => return err.into_response(),
        };
        match key {
            Some(key) => {
                request.extensions_mut().insert(AuthenticatedKey(key));
            }
            None if !origin_matches(request.headers(), state.auth.public_origin.as_deref()) => {
                return ApiError::CsrfRejected.into_response();
            }
            None => {}
        }
    }
    next.run(request).await
}

/// The API key that authenticates a request carrying no Talvoro cookie; `None` for every other
/// request, including one whose Bearer key does not authenticate. Only a database failure is an
/// error.
async fn authenticated_key(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<Option<ApiKeyPrincipal>, ApiError> {
    if !has_bearer(headers) || has_session_cookie(headers) || cookie_named(headers, PORTAL_COOKIE) {
        return Ok(None);
    }
    match authenticate_bearer(headers, state).await {
        Ok(key) => Ok(key),
        Err(ApiError::Unauthenticated) => Ok(None),
        Err(err) => Err(err),
    }
}

/// Whether the matched route serves the request's method, according to the OpenAPI document.
fn serves(request: &Request) -> bool {
    static SERVED: OnceLock<HashSet<(String, String)>> = OnceLock::new();
    let served = SERVED.get_or_init(|| {
        crate::openapi::document()
            .paths
            .paths
            .iter()
            .flat_map(|(path, item)| {
                [
                    ("POST", item.post.is_some()),
                    ("PUT", item.put.is_some()),
                    ("PATCH", item.patch.is_some()),
                    ("DELETE", item.delete.is_some()),
                ]
                .into_iter()
                .filter(|(_, served)| *served)
                .map(move |(method, _)| (path.clone(), method.to_owned()))
            })
            .collect()
    });
    request
        .extensions()
        .get::<MatchedPath>()
        .is_some_and(|path| {
            served.contains(&(
                path.as_str().to_owned(),
                request.method().as_str().to_owned(),
            ))
        })
}

/// Whether the request carries `Authorization: Bearer …`.
pub fn has_bearer(headers: &HeaderMap) -> bool {
    headers.get_all(AUTHORIZATION).iter().any(|value| {
        value
            .to_str()
            .ok()
            .and_then(|v| v.get(..7))
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("bearer "))
    })
}

fn origin_matches(headers: &HeaderMap, public_origin: Option<&str>) -> bool {
    let Some(public_origin) = public_origin else {
        return false;
    };
    let mut origins = headers.get_all(ORIGIN).iter();
    match (origins.next(), origins.next()) {
        (Some(origin), None) => origin.as_bytes() == public_origin.as_bytes(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_static(value));
        }
        map
    }

    #[test]
    fn only_exactly_one_matching_origin_passes() {
        let public = Some("https://ats.example.com");
        assert!(origin_matches(
            &headers(&[("origin", "https://ats.example.com")]),
            public
        ));
        for case in [
            headers(&[]),
            headers(&[("origin", "https://evil.example.com")]),
            headers(&[("origin", "https://ats.example.com.evil.com")]),
            headers(&[("origin", "null")]),
            headers(&[
                ("origin", "https://ats.example.com"),
                ("origin", "https://ats.example.com"),
            ]),
        ] {
            assert!(!origin_matches(&case, public), "{case:?}");
        }
        assert!(!origin_matches(
            &headers(&[("origin", "https://ats.example.com")]),
            None
        ));
    }

    #[test]
    fn bearer_is_recognized_case_insensitively() {
        assert!(has_bearer(&headers(&[("authorization", "Bearer tlv_x")])));
        assert!(has_bearer(&headers(&[("authorization", "bearer tlv_x")])));
        assert!(!has_bearer(&headers(&[("authorization", "Basic abc")])));
        assert!(!has_bearer(&headers(&[])));
    }
}
