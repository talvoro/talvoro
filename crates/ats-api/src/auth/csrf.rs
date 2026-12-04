//! The `Origin` check (spec §7.1, ADR 0003 §3).
//!
//! Every `POST`, `PUT`, `PATCH`, and `DELETE` that does not carry a Bearer key, signed in or not,
//! must carry exactly one `Origin` header equal to `PUBLIC_ORIGIN`; otherwise it gets
//! `403 csrf-rejected` before its handler runs. This covers the public sign-in route, so login
//! CSRF is blocked too. Bearer requests carry no ambient credential and skip the check. The
//! layer wraps matched routes only and checks only methods a route serves (every route is in
//! the OpenAPI document), so an unknown route is still `404` and a wrong method `405`.
//!
//! A `GET` that writes (the portal export records a request and an audit row) calls
//! [`cross_site_read`] itself, because the session cookie is `SameSite=Lax` and so reaches a
//! top-level `GET` from another site.

use std::collections::HashSet;
use std::sync::OnceLock;

use axum::extract::{MatchedPath, Request, State};
use axum::http::HeaderName;
use axum::http::header::{AUTHORIZATION, ORIGIN};
use axum::http::{HeaderMap, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::app::AppState;
use crate::error::ApiError;

/// Rejects an unsafe request without a Bearer key whose `Origin` is not `PUBLIC_ORIGIN`.
pub async fn require_origin(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let unsafe_method = matches!(
        *request.method(),
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );
    if unsafe_method
        && serves(&request)
        && !has_bearer(request.headers())
        && !origin_matches(request.headers(), state.auth.public_origin.as_deref())
    {
        return ApiError::CsrfRejected.into_response();
    }
    next.run(request).await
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

/// Whether a state-changing `GET` comes from another site: its `Sec-Fetch-Site` is present and is
/// not exactly one `same-origin` or `none`, or it carries an `Origin` that is not exactly one
/// `PUBLIC_ORIGIN`. A request with neither header (a client without fetch metadata) passes.
pub fn cross_site_read(headers: &HeaderMap, public_origin: Option<&str>) -> bool {
    static SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");
    let mut sites = headers.get_all(&SEC_FETCH_SITE).iter();
    let site_rejected = match (sites.next(), sites.next()) {
        (None, _) => false,
        (Some(site), None) => !matches!(site.as_bytes(), b"same-origin" | b"none"),
        (Some(_), Some(_)) => true,
    };
    site_rejected || (headers.contains_key(ORIGIN) && !origin_matches(headers, public_origin))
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
    fn a_cross_site_read_is_recognized_by_fetch_metadata_or_origin() {
        let public = Some("https://ats.example.com");
        for case in [
            headers(&[]),
            headers(&[("sec-fetch-site", "same-origin")]),
            headers(&[("sec-fetch-site", "none")]),
            headers(&[("origin", "https://ats.example.com")]),
            headers(&[
                ("sec-fetch-site", "same-origin"),
                ("origin", "https://ats.example.com"),
            ]),
        ] {
            assert!(!cross_site_read(&case, public), "{case:?}");
        }
        for case in [
            headers(&[("sec-fetch-site", "cross-site")]),
            headers(&[("sec-fetch-site", "same-site")]),
            headers(&[("sec-fetch-site", "SAME-ORIGIN")]),
            headers(&[
                ("sec-fetch-site", "same-origin"),
                ("sec-fetch-site", "none"),
            ]),
            headers(&[("origin", "https://evil.example.com")]),
            headers(&[("origin", "null")]),
            headers(&[
                ("sec-fetch-site", "same-origin"),
                ("origin", "https://evil.example.com"),
            ]),
            headers(&[
                ("origin", "https://ats.example.com"),
                ("origin", "https://ats.example.com"),
            ]),
        ] {
            assert!(cross_site_read(&case, public), "{case:?}");
        }
        assert!(cross_site_read(
            &headers(&[("origin", "https://ats.example.com")]),
            None
        ));
        assert!(!cross_site_read(&headers(&[]), None));
    }

    #[test]
    fn bearer_is_recognized_case_insensitively() {
        assert!(has_bearer(&headers(&[("authorization", "Bearer tlv_x")])));
        assert!(has_bearer(&headers(&[("authorization", "bearer tlv_x")])));
        assert!(!has_bearer(&headers(&[("authorization", "Basic abc")])));
        assert!(!has_bearer(&headers(&[])));
    }
}
