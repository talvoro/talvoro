//! The `x-request-id` header: accepted from the client when valid, generated otherwise, and
//! returned on every response. It is the `trace_id` of Problem Details and of log lines.

use axum::extract::Request;
use axum::http::{HeaderName, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;

pub const X_REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

/// The maximum accepted length of an incoming request ID.
pub const MAX_LEN: usize = 128;

/// The request ID of the current request, available as a request extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestId(String);

impl RequestId {
    /// Generates a new random ID (UUID v4).
    pub fn generate() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    /// Accepts a client-supplied ID: 1 to 128 visible ASCII characters (`0x21`–`0x7E`).
    pub fn parse(raw: &[u8]) -> Option<Self> {
        let valid = !raw.is_empty()
            && raw.len() <= MAX_LEN
            && raw.iter().all(|b| (0x21..=0x7e).contains(b));
        // Every byte is visible ASCII, so this is valid UTF-8.
        valid.then(|| Self(String::from_utf8_lossy(raw).into_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Middleware: resolves the request ID, stores it in the request, and echoes it on the response.
pub async fn request_id(mut request: Request, next: Next) -> Response {
    let id = request
        .headers()
        .get(&X_REQUEST_ID)
        .and_then(|value| RequestId::parse(value.as_bytes()))
        .unwrap_or_else(RequestId::generate);
    let header = HeaderValue::from_str(id.as_str()).expect("request IDs are visible ASCII");
    request.headers_mut().insert(X_REQUEST_ID, header.clone());
    request.extensions_mut().insert(id);
    let mut response = next.run(request).await;
    response.headers_mut().insert(X_REQUEST_ID, header);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn visible_ascii_up_to_128_is_accepted_verbatim(id in "[\\x21-\\x7e]{1,128}") {
            prop_assert_eq!(RequestId::parse(id.as_bytes()).map(|r| r.0), Some(id));
        }

        #[test]
        fn longer_ids_are_rejected(id in "[\\x21-\\x7e]{129,300}") {
            prop_assert!(RequestId::parse(id.as_bytes()).is_none());
        }

        #[test]
        fn any_non_visible_byte_is_rejected(
            prefix in "[\\x21-\\x7e]{0,60}",
            bad in prop_oneof![0x00u8..=0x20, Just(0x7fu8), 0x80u8..=0xff],
            suffix in "[\\x21-\\x7e]{0,60}",
        ) {
            let mut raw = prefix.into_bytes();
            raw.push(bad);
            raw.extend(suffix.into_bytes());
            prop_assert!(RequestId::parse(&raw).is_none());
        }
    }

    #[test]
    fn empty_is_rejected_and_generated_ids_are_valid() {
        assert!(RequestId::parse(b"").is_none());
        let generated = RequestId::generate();
        assert_eq!(
            RequestId::parse(generated.as_str().as_bytes()),
            Some(generated)
        );
    }
}
