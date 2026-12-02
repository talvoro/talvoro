//! Authentication for HTTP requests (spec §7.1, ADR 0003 §1-§3): the session cookie, the client
//! IP, the `Origin` check, and the [`AuthContext`] extractor.

pub mod csrf;
pub mod portal;
pub mod scope;

pub use scope::BusinessUnitScope;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use std::collections::BTreeMap;

use ats_core::auth::OrgRole;
use ats_core::auth::api_keys::{self, ApiKeyPrincipal};
use ats_core::auth::permissions::{
    ApiKeyGrant, AuthError, BusinessUnitFilter, BusinessUnitRole, OrgPermission, Permissions,
    UnitPermission,
};
use ats_core::auth::sessions::{self, SessionPrincipal, SessionToken};
use ats_core::extensions::pii::Viewer;
use ats_core::ids::{ApiKeyId, BusinessUnitId, OrganizationId, SessionId, UserId};
use ats_core::privacy::audit::Actor;
use ats_core::repo;
use ats_core::repo::candidates::CreatedBy;
use ats_core::tenancy::{TenantScope, TenantTx};
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue};
use ipnet::IpNet;
use sqlx::PgPool;

use crate::app::AppState;
use crate::error::ApiError;

/// The session cookie (spec §7.3). The `__Host-` prefix makes browsers require `Secure`,
/// `Path=/`, and no `Domain`.
pub const SESSION_COOKIE: &str = "__Host-talvoro_session";

/// The `Set-Cookie` value that stores `token`: `HttpOnly`, `Secure`, `SameSite=Lax`, `Path=/`,
/// no `Domain`, always, including on `localhost`.
pub fn session_cookie(token: &SessionToken) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={}; HttpOnly; Secure; SameSite=Lax; Path=/",
        token.cookie_value()
    ))
    .expect("a base64url token is a valid header value")
}

/// The `Set-Cookie` value that clears the session cookie.
pub fn cleared_session_cookie() -> HeaderValue {
    HeaderValue::from_static(
        "__Host-talvoro_session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0",
    )
}

/// Whether the request carries a `__Host-talvoro_session` cookie, well-formed or not.
pub fn has_session_cookie(headers: &HeaderMap) -> bool {
    cookie_named(headers, SESSION_COOKIE)
}

/// Whether the request carries a cookie called `name`.
pub(crate) fn cookie_named(headers: &HeaderMap, name: &str) -> bool {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .any(|(cookie, _)| cookie == name)
}

/// The key of an `Authorization: Bearer <key>` header: `Ok(None)` without an `Authorization`
/// header, the presented key for exactly one Bearer header, and `Err` for anything else (another
/// scheme, several headers, a value that is not text), which authenticates nothing.
pub fn bearer_key(headers: &HeaderMap) -> Result<Option<&str>, ApiError> {
    let mut values = headers.get_all(AUTHORIZATION).iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return if headers.contains_key(AUTHORIZATION) {
            Err(ApiError::Unauthenticated)
        } else {
            Ok(None)
        };
    };
    let value = value.to_str().map_err(|_| ApiError::Unauthenticated)?;
    match value.split_once(' ') {
        Some((scheme, key)) if scheme.eq_ignore_ascii_case("bearer") && !key.is_empty() => {
            Ok(Some(key))
        }
        _ => Err(ApiError::Unauthenticated),
    }
}

/// An API key that authenticated this request, found by the `Origin` check (spec §7.1), which
/// exempts only such a request. [`AuthContext`] uses it instead of looking the key up again.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AuthenticatedKey(pub ApiKeyPrincipal);

/// The principal of the request's Bearer key, if it carries exactly one valid key and no
/// session cookie: `Ok(None)` for a request without any `Authorization` header; `Err(401)` for
/// a key that is malformed, unknown, revoked, expired, or mismatched, or sent with a session
/// cookie (ADR 0003 §1, §4).
pub(crate) async fn authenticate_bearer(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<Option<ApiKeyPrincipal>, ApiError> {
    let Some(key) = bearer_key(headers)? else {
        return Ok(None);
    };
    if has_session_cookie(headers) {
        return Err(ApiError::Unauthenticated);
    }
    let principal = api_keys::authenticate(&state.pool, key, state.clock.now())
        .await?
        .ok_or(ApiError::Unauthenticated)?;
    Ok(Some(principal))
}

/// Refuses a request with an `Authorization` header: `401 unauthenticated` before the body is
/// read. On every route that sets or clears the session cookie (sign-in, sign-out, accepting an
/// invitation), so a request that carries a Bearer key never touches a browser session.
pub struct NoBearer;

impl<S: Send + Sync> FromRequestParts<S> for NoBearer {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        if parts.headers.contains_key(AUTHORIZATION) {
            return Err(ApiError::Unauthenticated);
        }
        Ok(Self)
    }
}

/// The session token in the request's cookies, if one is present and well-formed.
pub fn session_token(headers: &HeaderMap) -> Option<SessionToken> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == SESSION_COOKIE)
        .and_then(|(_, value)| SessionToken::from_cookie_value(value.trim()))
}

/// The client's IP address: the socket peer, unless the peer is a trusted proxy
/// (`TRUSTED_PROXY_CIDRS`); then the rightmost `X-Forwarded-For` entry that is not itself a
/// trusted proxy (ADR 0003 §2). Entries left of it were written by the client and are ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |info| info.0.ip());
        Ok(ClientIp(client_ip(
            peer,
            &parts.headers,
            &state.auth.trusted_proxies,
        )))
    }
}

/// See [`ClientIp`].
pub fn client_ip(peer: IpAddr, headers: &HeaderMap, trusted: &[IpNet]) -> IpAddr {
    let canonical = |ip: IpAddr| match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
        v4 => v4,
    };
    let is_trusted = |ip: IpAddr| trusted.iter().any(|net| net.contains(&ip));
    let mut current = canonical(peer);
    if !is_trusted(current) {
        return current;
    }
    let entries: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .collect();
    for entry in entries.into_iter().rev() {
        let parsed = entry
            .parse::<IpAddr>()
            .ok()
            .or_else(|| entry.parse::<SocketAddr>().ok().map(|addr| addr.ip()));
        let Some(ip) = parsed.map(canonical) else {
            // Not an address: written by the client, not by a trusted proxy.
            return current;
        };
        current = ip;
        if !is_trusted(ip) {
            return ip;
        }
    }
    current
}

/// Who makes a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Principal {
    /// A signed-in user (cookie session).
    User { user_id: UserId, org_role: OrgRole },
    /// An API key (`Authorization: Bearer`).
    ApiKey {
        api_key_id: ApiKeyId,
        grant: ApiKeyGrant,
    },
}

/// The credential a request authenticated with.
#[derive(Debug, Clone, Copy)]
enum Credential {
    Session(SessionPrincipal),
    ApiKey(ApiKeyPrincipal),
}

impl Credential {
    fn scope(&self) -> &TenantScope {
        match self {
            Self::Session(session) => &session.scope,
            Self::ApiKey(key) => &key.scope,
        }
    }
}

/// The authenticated caller of one request, loaded on every request with no cache (ADR 0003
/// §1): who it is, its business unit roles, and the permissions the role matrix gives them
/// (spec §6). The only public way to open a [`TenantTx`].
///
/// Exactly one credential is accepted: the session cookie, or an API key in
/// `Authorization: Bearer`. A request with both, a key that does not authenticate, or an
/// `Authorization` header of another scheme is `401 unauthenticated`.
#[derive(Debug, Clone)]
pub struct AuthContext {
    pub organization_id: OrganizationId,
    pub principal: Principal,
    /// The business unit role per unit: a member's memberships, or a business unit key's one
    /// unit. Empty for owners, admins, and organization-wide keys, who act in every unit.
    pub memberships: BTreeMap<BusinessUnitId, BusinessUnitRole>,
    /// Set for cookie sessions.
    pub session_id: Option<SessionId>,
    permissions: Permissions,
    credential: Credential,
    pool: PgPool,
}

impl AuthContext {
    /// A transaction bound to the caller's organization.
    pub async fn tenant_tx(&self) -> Result<TenantTx, ApiError> {
        Ok(TenantTx::begin(&self.pool, self.credential.scope()).await?)
    }

    /// The cookie session, or `None` for an API key.
    pub fn session(&self) -> Option<&SessionPrincipal> {
        match &self.credential {
            Credential::Session(session) => Some(session),
            Credential::ApiKey(_) => None,
        }
    }

    /// The signed-in user, or `None` for an API key.
    pub fn user_id(&self) -> Option<UserId> {
        match self.principal {
            Principal::User { user_id, .. } => Some(user_id),
            Principal::ApiKey { .. } => None,
        }
    }

    /// The API key, or `None` for a signed-in user.
    pub fn api_key_id(&self) -> Option<ApiKeyId> {
        match self.principal {
            Principal::ApiKey { api_key_id, .. } => Some(api_key_id),
            Principal::User { .. } => None,
        }
    }

    /// The user a change is attributed to where a user is required (an invitation's inviter):
    /// the signed-in user, or the user who created the API key (ADR 0003 §4 keeps `created_by`
    /// for audit).
    pub fn responsible_user(&self) -> UserId {
        match &self.credential {
            Credential::Session(session) => session.user_id,
            Credential::ApiKey(key) => key.created_by,
        }
    }

    /// The caller as the compliance audit trail records it.
    pub fn actor(&self) -> Actor {
        match self.principal {
            Principal::User { user_id, .. } => Actor::User(user_id),
            Principal::ApiKey { api_key_id, .. } => Actor::ApiKey(api_key_id),
        }
    }

    /// The caller as a created record names it.
    pub fn created_by(&self) -> CreatedBy {
        match self.principal {
            Principal::User { user_id, .. } => CreatedBy::User(user_id),
            Principal::ApiKey { api_key_id, .. } => CreatedBy::ApiKey(api_key_id),
        }
    }

    /// The caller's permissions.
    pub fn permissions(&self) -> &Permissions {
        &self.permissions
    }

    /// `Ok` when the caller holds the organization permission, else `403 forbidden`.
    pub fn require(&self, permission: OrgPermission) -> Result<(), AuthError> {
        self.permissions.require(permission)
    }

    /// `Ok` when the caller holds the permission in `business_unit`, else `403 forbidden`. The
    /// unit must already be known to belong to the caller's organization: a unit of another
    /// organization is `404 not-found`, which [`BusinessUnitScope`] (or the handler's own
    /// lookup) decides first. A business unit key sees no other unit of its organization: there
    /// it is `404 not-found` too.
    pub fn require_in(
        &self,
        business_unit: BusinessUnitId,
        permission: UnitPermission,
    ) -> Result<(), AuthError> {
        self.permissions.require_in(business_unit, permission)
    }

    /// The caller as the PII masker sees it (spec §9.1): its business unit role per unit, a
    /// business unit key's role in its unit included, so the Enterprise masker masks a
    /// `client_reviewer` key as it masks a `client_reviewer` member.
    pub fn viewer(&self) -> Viewer<'_> {
        Viewer::new(&self.memberships)
    }

    /// The business units the caller may read.
    pub fn visible_business_units(&self) -> BusinessUnitFilter {
        self.permissions.visible_business_units()
    }

    /// The context of an authenticated session: loads the user's memberships in a tenant
    /// transaction and applies the role matrix.
    pub(crate) async fn for_session(
        session: SessionPrincipal,
        pool: PgPool,
    ) -> Result<Self, ApiError> {
        let memberships = match session.org_role {
            // Owners and admins act in every unit; any stored membership is ignored.
            OrgRole::Owner | OrgRole::Admin => BTreeMap::new(),
            OrgRole::Member => {
                let mut tx = TenantTx::begin(&pool, &session.scope).await?;
                let memberships = repo::memberships::for_user(&mut tx, session.user_id).await?;
                tx.commit().await?;
                memberships
            }
        };
        Ok(Self {
            organization_id: session.organization_id(),
            principal: Principal::User {
                user_id: session.user_id,
                org_role: session.org_role,
            },
            permissions: Permissions::for_user(session.org_role, &memberships),
            memberships,
            session_id: Some(session.session_id),
            credential: Credential::Session(session),
            pool,
        })
    }

    /// The context of an authenticated API key: its grant, through the role matrix (spec §6.2).
    pub(crate) fn for_api_key(key: ApiKeyPrincipal, pool: PgPool) -> Self {
        let memberships = match key.grant {
            ApiKeyGrant::OrganizationAdmin => BTreeMap::new(),
            ApiKeyGrant::BusinessUnit {
                business_unit_id,
                role,
            } => BTreeMap::from([(business_unit_id, role)]),
        };
        Self {
            organization_id: key.organization_id(),
            principal: Principal::ApiKey {
                api_key_id: key.api_key_id,
                grant: key.grant,
            },
            permissions: Permissions::for_api_key(&key.grant),
            memberships,
            session_id: None,
            credential: Credential::ApiKey(key),
            pool,
        }
    }
}

impl FromRequestParts<AppState> for AuthContext {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if parts.headers.contains_key(AUTHORIZATION) {
            // Exactly one credential: a key sent with a session cookie is `401`.
            if has_session_cookie(&parts.headers) {
                return Err(ApiError::Unauthenticated);
            }
            let key = match parts.extensions.get::<AuthenticatedKey>() {
                Some(AuthenticatedKey(key)) => *key,
                None => authenticate_bearer(&parts.headers, state)
                    .await?
                    .ok_or(ApiError::Unauthenticated)?,
            };
            return Ok(Self::for_api_key(key, state.pool.clone()));
        }
        let Some(token) = session_token(&parts.headers) else {
            return Err(ApiError::Unauthenticated);
        };
        let now = state.clock.now();
        let session = sessions::authenticate(&state.pool, &token, now, &state.auth.sessions)
            .await?
            .ok_or(ApiError::Unauthenticated)?;
        Self::for_session(session, state.pool.clone()).await
    }
}

/// The session of a request that may or may not be signed in: `None` without a cookie or with
/// one that no longer authenticates. Used by sign-out, which succeeds either way.
pub async fn optional_session(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<Option<AuthContext>, ApiError> {
    let Some(token) = session_token(headers) else {
        return Ok(None);
    };
    let now = state.clock.now();
    match sessions::authenticate(&state.pool, &token, now, &state.auth.sessions).await? {
        Some(session) => Ok(Some(
            AuthContext::for_session(session, state.pool.clone()).await?,
        )),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xff(values: &[&'static str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append("x-forwarded-for", HeaderValue::from_static(value));
        }
        headers
    }

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn forwarded_for_is_ignored_unless_the_peer_is_trusted() {
        let trusted: Vec<IpNet> = vec!["10.0.0.0/8".parse().unwrap()];
        let headers = xff(&["203.0.113.9"]);
        assert_eq!(
            client_ip(ip("198.51.100.1"), &headers, &trusted),
            ip("198.51.100.1")
        );
        assert_eq!(
            client_ip(ip("198.51.100.1"), &headers, &[]),
            ip("198.51.100.1")
        );
    }

    #[test]
    fn the_rightmost_untrusted_entry_is_the_client() {
        let trusted: Vec<IpNet> = vec!["10.0.0.0/8".parse().unwrap()];
        // The client spoofed the first entry; the proxy appended the real address.
        let headers = xff(&["192.0.2.66, 203.0.113.9", "10.0.0.7"]);
        assert_eq!(
            client_ip(ip("10.0.0.5"), &headers, &trusted),
            ip("203.0.113.9")
        );
        // Every entry is a trusted proxy: the leftmost is the best answer.
        let headers = xff(&["10.0.0.9, 10.0.0.8"]);
        assert_eq!(
            client_ip(ip("10.0.0.5"), &headers, &trusted),
            ip("10.0.0.9")
        );
        // No header: the proxy itself.
        assert_eq!(
            client_ip(ip("10.0.0.5"), &xff(&[]), &trusted),
            ip("10.0.0.5")
        );
        // Garbage stops the walk at the last trusted hop.
        let headers = xff(&["203.0.113.9, garbage, 10.0.0.8"]);
        assert_eq!(
            client_ip(ip("10.0.0.5"), &headers, &trusted),
            ip("10.0.0.8")
        );
        // IPv4-mapped peers count as IPv4.
        let headers = xff(&["203.0.113.9"]);
        assert_eq!(
            client_ip(ip("::ffff:10.0.0.5"), &headers, &trusted),
            ip("203.0.113.9")
        );
    }

    #[test]
    fn session_tokens_are_read_from_any_cookie_header() {
        let token = SessionToken::generate();
        let mut headers = HeaderMap::new();
        headers.append(COOKIE, HeaderValue::from_static("theme=dark"));
        headers.append(
            COOKIE,
            HeaderValue::from_str(&format!("a=b; {SESSION_COOKIE}={}", token.cookie_value()))
                .unwrap(),
        );
        assert_eq!(session_token(&headers), Some(token));
        let mut headers = HeaderMap::new();
        headers.append(
            COOKIE,
            HeaderValue::from_static("__Host-talvoro_session=bad"),
        );
        assert!(session_token(&headers).is_none());
    }

    #[test]
    fn the_cookie_has_exactly_the_required_attributes() {
        let token = SessionToken::generate();
        let cookie = session_cookie(&token);
        assert_eq!(
            cookie.to_str().unwrap(),
            format!(
                "__Host-talvoro_session={}; HttpOnly; Secure; SameSite=Lax; Path=/",
                token.cookie_value()
            )
        );
        assert!(
            !cleared_session_cookie()
                .to_str()
                .unwrap()
                .contains("Domain")
        );
    }
}
