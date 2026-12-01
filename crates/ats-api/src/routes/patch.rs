//! Helpers for the bodies of `PATCH` requests, shared by every route that takes one.

use serde::{Deserialize, Deserializer};

/// A member that is present, possibly `null`: `Some(None)` for `null`, `Some(Some(_))` for a
/// value. A missing member stays `None` through `#[serde(default)]`.
pub(crate) fn present<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(deserializer).map(Some)
}
