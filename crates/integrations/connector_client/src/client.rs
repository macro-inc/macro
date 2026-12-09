//! [`ConnectorClient`]: the OAuth client and the JSON resource calls.

use std::sync::Arc;
use std::time::Duration;

use http::{HeaderMap, Method, StatusCode, header};
use reqwest::RequestBuilder;
use serde::de::DeserializeOwned;
use tracing::field::Empty;
use tracing::{Instrument, Span};
use url::Url;

use crate::proofs::{self, ASSERTION_TYPE, Actor, Nonces};
use crate::signer::Signer;
use crate::wire::{
    ConnectionDetail, Grant, GrantAction, GrantDeleted, GrantId, Metadata, OAuthErrorBody,
    OAuthErrorCode, ParResponse, Provider, Secret, ServiceError, TokenResponse, VendorRevoke,
};
use crate::{ClientOptions, DEFAULT_RETRY_AFTER_SECS, Error, Result};

/// Where RFC 8414 puts the metadata, under the issuer.
const METADATA_PATH: &str = ".well-known/oauth-authorization-server";

/// The scope of the catalog token.
pub const CATALOG_SCOPE: &str = "catalog";

/// The scopes of the Grant Management token.
pub const GRANT_MANAGEMENT_SCOPE: &str = "grant_management_query grant_management_revoke";

/// The header `DELETE /grants/{id}`'s 204 names the vendor revocation in.
const VENDOR_REVOKE_HEADER: &str = "connector-vendor-revoke";

/// The scope every connect asks for.
const OFFLINE_ACCESS: &str = "offline_access";

/// The span field each call records its outcome in.
const OUTCOME: &str = "connector.outcome";

/// A PKCE pair (RFC 7636, S256). The verifier stays with the client.
#[derive(Debug)]
pub struct Pkce {
    /// The verifier, sent only with the code.
    pub verifier: Secret,
    /// Its S256 challenge, sent with PAR.
    pub challenge: String,
}

impl Pkce {
    /// A fresh pair (the `oauth2` crate's: 32 random bytes, base64url).
    pub fn generate() -> Self {
        let (challenge, verifier) = oauth2::PkceCodeChallenge::new_random_sha256();
        Pkce {
            verifier: Secret::new(verifier.secret().as_str()),
            challenge: challenge.as_str().to_owned(),
        }
    }

    /// The pair for a stored `verifier`.
    pub fn from_verifier(verifier: Secret) -> Self {
        let code_verifier = oauth2::PkceCodeVerifier::new(verifier.expose().to_owned());
        let challenge = oauth2::PkceCodeChallenge::from_code_verifier_sha256(&code_verifier);
        Pkce {
            verifier,
            challenge: challenge.as_str().to_owned(),
        }
    }
}

/// A fresh `state` (the `oauth2` crate's CSRF token: 16 random bytes,
/// base64url).
pub fn random_state() -> Secret {
    Secret::new(oauth2::CsrfToken::new_random().secret().as_str())
}

/// What a connect asks the connector for (PAR, RFC 9126).
#[derive(Debug)]
pub struct AuthorizationRequest<'a> {
    /// The exact registered redirect URI.
    pub redirect_uri: &'a Url,
    /// The CSRF state the redirect brings back.
    pub state: &'a Secret,
    /// The S256 PKCE challenge.
    pub code_challenge: &'a str,
    /// What to connect.
    pub authorization_details: &'a [ConnectionDetail],
    /// An existing grant to merge into or replace.
    pub grant: Option<(&'a GrantId, GrantAction)>,
}

/// The connector's OAuth and resource API for one client: see the
/// [crate docs](crate).
#[derive(Clone)]
pub struct ConnectorClient {
    pub(crate) http: reqwest::Client,
    pub(crate) metadata: Arc<Metadata>,
    client_id: Arc<str>,
    pub(crate) signer: Arc<dyn Signer>,
    pub(crate) nonces: Arc<Nonces>,
    call_timeout: Duration,
}

impl std::fmt::Debug for ConnectorClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ConnectorClient")
            .field("issuer", &self.metadata.issuer)
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

/// The HTTP client every call shares: no redirects, no decompression.
pub(crate) fn http_client(options: &ClientOptions) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(options.connect_timeout)
        .read_timeout(options.idle_timeout)
        .redirect(reqwest::redirect::Policy::none())
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .build()
        .map_err(|error| {
            tracing::error!(error = ?error, "the connector's HTTP client could not be built");
            Error::Unavailable
        })
}

impl ConnectorClient {
    /// Reads the metadata of the connector `issuer` (its issuer string,
    /// e.g. `https://connect.macro.com`), from `metadata_url` when given (a
    /// network that reaches the connector at another address), else from
    /// `{issuer}/.well-known/oauth-authorization-server`. The metadata must
    /// name exactly `issuer`.
    pub async fn discover(
        issuer: &str,
        metadata_url: Option<Url>,
        client_id: &str,
        signer: Arc<dyn Signer>,
        options: ClientOptions,
    ) -> Result<Self> {
        let span = tracing::info_span!("connector_client.discover", connector.outcome = Empty);
        let http = http_client(&options)?;
        let call = async {
            let url = match metadata_url {
                Some(url) => url,
                None => {
                    let base = Url::parse(&format!("{}/", issuer.trim_end_matches('/')))
                        .map_err(|_| Error::Invalid("the issuer is not a URL".into()))?;
                    base.join(METADATA_PATH)
                        .map_err(|_| Error::Invalid("the issuer is not a URL".into()))?
                }
            };
            let mut headers = HeaderMap::new();
            macro_tower_layers::inject_trace_headers(&mut headers);
            let response = http
                .get(url)
                .headers(headers)
                .timeout(options.call_timeout)
                .send()
                .await
                .map_err(transport_error)?;
            if !response.status().is_success() {
                tracing::warn!(status = response.status().as_u16(), "no connector metadata");
                return Err(Error::Unavailable);
            }
            let metadata: Metadata = response.json().await.map_err(|_| Error::Unavailable)?;
            if metadata.issuer != issuer {
                tracing::error!("the connector's metadata names another issuer");
                return Err(Error::Invalid("the metadata names another issuer".into()));
            }
            Ok(metadata)
        };
        let metadata = traced(span, call).await?;
        Ok(ConnectorClient::from_metadata(
            http, metadata, client_id, signer, options,
        ))
    }

    /// A client over metadata already read.
    pub fn from_metadata(
        http: reqwest::Client,
        metadata: Metadata,
        client_id: &str,
        signer: Arc<dyn Signer>,
        options: ClientOptions,
    ) -> Self {
        ConnectorClient {
            http,
            metadata: Arc::new(metadata),
            client_id: Arc::from(client_id),
            signer,
            nonces: Arc::new(Nonces::default()),
            call_timeout: options.call_timeout,
        }
    }

    /// The connector's metadata.
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    /// This client's id.
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    /// The issuer string, which a redirect's `iss` must equal (RFC 9207).
    pub fn issuer(&self) -> &str {
        &self.metadata.issuer
    }

    /// The signer of this client's assertions and proofs.
    pub fn signer(&self) -> &Arc<dyn Signer> {
        &self.signer
    }

    /// Pushes `request` (RFC 9126), the client authenticated and the code
    /// bound to this client's DPoP key.
    pub async fn push_authorization_request(
        &self,
        request: &AuthorizationRequest<'_>,
    ) -> Result<ParResponse> {
        let span = tracing::info_span!(
            "connector_client.par",
            grant_id = request.grant.map(|(id, _)| id.as_str()).unwrap_or_default(),
            connector.outcome = Empty,
        );
        let details = serde_json::to_string(request.authorization_details)
            .map_err(|_| Error::Invalid("the authorization details don't serialize".into()))?;
        let mut form = vec![
            ("response_type", "code".to_owned()),
            ("redirect_uri", request.redirect_uri.as_str().to_owned()),
            ("state", request.state.expose().to_owned()),
            ("code_challenge", request.code_challenge.to_owned()),
            ("code_challenge_method", "S256".to_owned()),
            ("scope", OFFLINE_ACCESS.to_owned()),
            ("authorization_details", details),
        ];
        if let Some((grant_id, action)) = request.grant {
            form.push(("grant_id", grant_id.as_str().to_owned()));
            form.push(("grant_management_action", action.as_str().to_owned()));
        }
        let url = self.metadata.pushed_authorization_request_endpoint.clone();
        traced(span, self.oauth_json(url, form)).await
    }

    /// Where the browser goes for `request_uri`: the authorization
    /// endpoint with `client_id` and `request_uri` only.
    pub fn authorize_url(&self, request_uri: &str) -> Url {
        let mut url = self.metadata.authorization_endpoint.clone();
        url.query_pairs_mut()
            .clear()
            .append_pair("client_id", &self.client_id)
            .append_pair("request_uri", request_uri);
        url
    }

    /// Redeems `code` with its PKCE `verifier` and the `redirect_uri` it was
    /// asked for.
    pub async fn exchange_code(
        &self,
        code: &Secret,
        verifier: &Secret,
        redirect_uri: &Url,
    ) -> Result<TokenResponse> {
        let span = tracing::info_span!("connector_client.exchange_code", connector.outcome = Empty);
        let form = vec![
            ("grant_type", "authorization_code".to_owned()),
            ("code", code.expose().to_owned()),
            ("code_verifier", verifier.expose().to_owned()),
            ("redirect_uri", redirect_uri.as_str().to_owned()),
        ];
        let url = self.metadata.token_endpoint.clone();
        traced(span, self.oauth_json(url, form)).await
    }

    /// A fresh access token for the grant `refresh_token` belongs to.
    pub async fn refresh(&self, refresh_token: &Secret) -> Result<TokenResponse> {
        let span = tracing::info_span!("connector_client.refresh", connector.outcome = Empty);
        let form = vec![
            ("grant_type", "refresh_token".to_owned()),
            ("refresh_token", refresh_token.expose().to_owned()),
        ];
        let url = self.metadata.token_endpoint.clone();
        traced(span, self.oauth_json(url, form)).await
    }

    /// A client credentials token for `scope` (no grant).
    pub async fn client_credentials(&self, scope: &str) -> Result<TokenResponse> {
        let span = tracing::info_span!(
            "connector_client.client_credentials",
            scope,
            connector.outcome = Empty
        );
        let form = vec![
            ("grant_type", "client_credentials".to_owned()),
            ("scope", scope.to_owned()),
        ];
        let url = self.metadata.token_endpoint.clone();
        traced(span, self.oauth_json(url, form)).await
    }

    /// Revokes `token` (RFC 7009). Revoking a refresh token ends its
    /// grant's access tokens.
    pub async fn revoke(&self, token: &Secret, hint: &str) -> Result<()> {
        let span = tracing::info_span!("connector_client.revoke", connector.outcome = Empty);
        let form = vec![
            ("token", token.expose().to_owned()),
            ("token_type_hint", hint.to_owned()),
        ];
        let url = self.metadata.revocation_endpoint.clone();
        let call = async {
            let (status, _, body) = self.oauth_post(url, form).await?;
            match status.is_success() {
                true => Ok(()),
                false => Err(oauth_error(status, &body)),
            }
        };
        traced(span, call).await
    }

    /// The grant `grant_id` (Grant Management §6.4), with a Grant
    /// Management token from [`ConnectorClient::client_credentials`].
    pub async fn grant(&self, management_token: &Secret, grant_id: &GrantId) -> Result<Grant> {
        let span = tracing::info_span!(
            "connector_client.grant",
            grant_id = %grant_id,
            connector.outcome = Empty
        );
        let url = self.grant_url(grant_id)?;
        let call = async {
            let (status, headers, body) = self
                .resource(Method::GET, url, management_token, &Actor::default())
                .await?;
            json_answer(status, &headers, &body)
        };
        traced(span, call).await
    }

    /// Deletes the grant `grant_id` (Grant Management §6.5): its tokens are
    /// revoked, the vendor's grant revoked where possible. A bare 204 means
    /// the vendor's grant was not revoked.
    pub async fn delete_grant(
        &self,
        management_token: &Secret,
        grant_id: &GrantId,
    ) -> Result<VendorRevoke> {
        let span = tracing::info_span!(
            "connector_client.delete_grant",
            grant_id = %grant_id,
            connector.outcome = Empty
        );
        let url = self.grant_url(grant_id)?;
        let call = async {
            let (status, headers, body) = self
                .resource(Method::DELETE, url, management_token, &Actor::default())
                .await?;
            if status == StatusCode::NO_CONTENT {
                // Wire amendment 9: the outcome is a header; none is
                // not_revocable.
                let revoke = headers
                    .get(VENDOR_REVOKE_HEADER)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| {
                        serde_json::from_value(serde_json::Value::String(value.trim().into())).ok()
                    })
                    .unwrap_or(VendorRevoke::NotRevocable);
                return Ok(revoke);
            }
            json_answer::<GrantDeleted>(status, &headers, &body)
                .map(|deleted| deleted.vendor_revoke)
        };
        traced(span, call).await
    }

    /// The catalog, with a catalog token from
    /// [`ConnectorClient::client_credentials`].
    pub async fn providers(&self, catalog_token: &Secret) -> Result<Vec<Provider>> {
        let span = tracing::info_span!("connector_client.providers", connector.outcome = Empty);
        let url = self.metadata.connector_providers_endpoint.clone();
        let call = async {
            let (status, headers, body) = self
                .resource(Method::GET, url, catalog_token, &Actor::default())
                .await?;
            json_answer(status, &headers, &body)
        };
        traced(span, call).await
    }

    /// A DPoP proof for a resource request (`method` on `url`) with
    /// `access_token`, echoing the origin's latest nonce: for a caller that
    /// sends the request itself (egress). Feed its answers' headers to
    /// [`ConnectorClient::observe_nonce`].
    pub async fn resource_proof(
        &self,
        method: &Method,
        url: &Url,
        access_token: &Secret,
        actor: &Actor,
    ) -> Result<String> {
        let nonce = self.nonces.get(url);
        proofs::dpop_proof(
            self.signer.as_ref(),
            method,
            url,
            Some(access_token.expose()),
            nonce.as_deref(),
            actor,
        )
        .await
        .map_err(sign_error)
    }

    /// Asks the resource server at `url` for a fresh nonce, for a caller
    /// whose own request was refused with `use_dpop_nonce` but couldn't
    /// read the nonce the refusal carried (an MCP transport): a `GET` with
    /// `access_token` and a proof without a nonce, which the connector
    /// refuses before forwarding, answering with a nonce. Says whether one
    /// came back.
    pub async fn probe_nonce(&self, url: &Url, access_token: &Secret) -> Result<bool> {
        let proof = proofs::dpop_proof(
            self.signer.as_ref(),
            &Method::GET,
            url,
            Some(access_token.expose()),
            None,
            &Actor::default(),
        )
        .await
        .map_err(sign_error)?;
        let request = self
            .http
            .get(url.clone())
            .header(header::AUTHORIZATION, dpop_authorization(access_token)?);
        let mut headers = HeaderMap::new();
        headers.insert(proofs::DPOP_HEADER, sensitive(&proof)?);
        // Only the head is needed: the body is dropped unread.
        let response = request
            .headers(headers)
            .timeout(self.call_timeout)
            .send()
            .await
            .map_err(transport_error)?;
        Ok(self.nonces.observe(url, response.headers()))
    }

    /// Keeps the `DPoP-Nonce` an answer from `url` carried; says whether
    /// it had one.
    pub fn observe_nonce(&self, url: &Url, headers: &HeaderMap) -> bool {
        self.nonces.observe(url, headers)
    }

    /// `{grant_management_endpoint}/{grant_id}`.
    fn grant_url(&self, grant_id: &GrantId) -> Result<Url> {
        let mut url = self.metadata.grant_management_endpoint.clone();
        url.path_segments_mut()
            .map_err(|()| Error::Invalid("the grant endpoint can't take a path".into()))?
            .pop_if_empty()
            .push(grant_id.as_str());
        Ok(url)
    }

    /// An OAuth endpoint's JSON success, or its error.
    async fn oauth_json<T: DeserializeOwned>(
        &self,
        url: Url,
        form: Vec<(&'static str, String)>,
    ) -> Result<T> {
        let (status, _, body) = self.oauth_post(url, form).await?;
        if !status.is_success() {
            return Err(oauth_error(status, &body));
        }
        serde_json::from_slice(&body).map_err(|_| {
            tracing::warn!(
                status = status.as_u16(),
                "the connector's answer isn't its JSON"
            );
            Error::Unavailable
        })
    }

    /// POSTs `form` to an OAuth endpoint with a fresh client assertion and
    /// DPoP proof, once more with the nonce a `use_dpop_nonce` answer gave.
    async fn oauth_post(
        &self,
        url: Url,
        form: Vec<(&'static str, String)>,
    ) -> Result<(StatusCode, HeaderMap, bytes::Bytes)> {
        let mut retried = false;
        loop {
            let assertion = proofs::client_assertion(
                self.signer.as_ref(),
                &self.client_id,
                &self.metadata.issuer,
            )
            .await
            .map_err(sign_error)?;
            let nonce = self.nonces.get(&url);
            let proof = proofs::dpop_proof(
                self.signer.as_ref(),
                &Method::POST,
                &url,
                None,
                nonce.as_deref(),
                &Actor::default(),
            )
            .await
            .map_err(sign_error)?;
            let mut fields = form.clone();
            fields.push(("client_id", self.client_id.to_string()));
            fields.push(("client_assertion_type", ASSERTION_TYPE.to_owned()));
            fields.push(("client_assertion", assertion));
            let body = serde_urlencoded::to_string(&fields)
                .map_err(|_| Error::Invalid("the form doesn't encode".into()))?;
            let request = self
                .http
                .post(url.clone())
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(header::ACCEPT, "application/json")
                .body(body);
            let (status, headers, body) = self.send(request, &proof).await?;
            let fresh_nonce = self.nonces.observe(&url, &headers);
            let wants_nonce = status == StatusCode::BAD_REQUEST
                && serde_json::from_slice::<OAuthErrorBody>(&body)
                    .is_ok_and(|error| error.error == OAuthErrorCode::UseDpopNonce);
            if wants_nonce && fresh_nonce && !retried {
                retried = true;
                continue;
            }
            return Ok((status, headers, body));
        }
    }

    /// A JSON resource request with `token`, once more with the nonce a
    /// `use_dpop_nonce` 401 gave.
    async fn resource(
        &self,
        method: Method,
        url: Url,
        token: &Secret,
        actor: &Actor,
    ) -> Result<(StatusCode, HeaderMap, bytes::Bytes)> {
        let mut retried = false;
        loop {
            let proof = self.resource_proof(&method, &url, token, actor).await?;
            let request = self
                .http
                .request(method.clone(), url.clone())
                .header(header::AUTHORIZATION, dpop_authorization(token)?)
                .header(header::ACCEPT, "application/json");
            let (status, headers, body) = self.send(request, &proof).await?;
            let fresh_nonce = self.nonces.observe(&url, &headers);
            if resource_challenge(status, &headers) == Some(Challenge::UseNonce)
                && fresh_nonce
                && !retried
            {
                retried = true;
                continue;
            }
            return Ok((status, headers, body));
        }
    }

    /// Sends `request` with `proof` and the trace context, the answer read
    /// whole within the call timeout.
    async fn send(
        &self,
        request: RequestBuilder,
        proof: &str,
    ) -> Result<(StatusCode, HeaderMap, bytes::Bytes)> {
        let mut headers = HeaderMap::new();
        headers.insert(proofs::DPOP_HEADER, sensitive(proof)?);
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = request
            .headers(headers)
            .timeout(self.call_timeout)
            .send()
            .await
            .map_err(transport_error)?;
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.bytes().await.map_err(transport_error)?;
        Ok((status, headers, body))
    }
}

/// A header value never printed by `Debug`.
pub(crate) fn sensitive(value: &str) -> Result<http::HeaderValue> {
    let mut value = http::HeaderValue::from_str(value)
        .map_err(|_| Error::Invalid("not a valid header value".into()))?;
    value.set_sensitive(true);
    Ok(value)
}

/// `Authorization: DPoP <token>`.
pub(crate) fn dpop_authorization(token: &Secret) -> Result<http::HeaderValue> {
    sensitive(&format!("DPoP {}", token.expose()))
}

/// What the connector's 401 asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Challenge {
    /// Retry with the nonce given.
    UseNonce,
    /// The token is dead.
    InvalidToken,
}

/// The DPoP challenge a 401 carries (RFC 9449 §7.1), if any: for a caller
/// that sends resource requests itself (egress, an MCP transport).
pub fn resource_challenge(status: StatusCode, headers: &HeaderMap) -> Option<Challenge> {
    if status != StatusCode::UNAUTHORIZED {
        return None;
    }
    // Only a DPoP challenge is the connector's: a provider's own 401
    // (a Bearer challenge, or none) passes through the proxy as its answer.
    let challenges: Vec<&str> = headers
        .get_all(header::WWW_AUTHENTICATE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter(|challenge| {
            challenge
                .get(..5)
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case("dpop "))
        })
        .collect();
    if challenges.is_empty() {
        return None;
    }
    let nonce = challenges
        .iter()
        .any(|challenge| challenge.contains("error=\"use_dpop_nonce\""));
    Some(match nonce {
        true => Challenge::UseNonce,
        false => Challenge::InvalidToken,
    })
}

/// The error an OAuth endpoint's refusal is.
fn oauth_error(status: StatusCode, body: &[u8]) -> Error {
    match serde_json::from_slice::<OAuthErrorBody>(body) {
        Ok(error) => {
            tracing::warn!(
                status = status.as_u16(),
                error = ?error.error,
                error_description = error.error_description.as_deref().map(loggable),
                error_uri = error.error_uri.as_deref().map(loggable),
                "the connector refused"
            );
            Error::OAuth(error.error)
        }
        Err(_) if status == StatusCode::TOO_MANY_REQUESTS => Error::RateLimited {
            retry_after_secs: DEFAULT_RETRY_AFTER_SECS,
        },
        Err(_) => {
            tracing::warn!(status = status.as_u16(), "the connector failed");
            Error::Unavailable
        }
    }
}

/// The longest connector-written text a log carries, in characters.
const LOGGED_TEXT_CHARS: usize = 300;

/// Connector-written text (an `error_description`, an `error_uri`, an
/// `invalid` message) fit for a log line: control characters dropped, cut
/// to [`LOGGED_TEXT_CHARS`].
pub(crate) fn loggable(text: &str) -> String {
    let mut chars = text.chars().filter(|c| !c.is_control());
    let mut out: String = chars.by_ref().take(LOGGED_TEXT_CHARS).collect();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

/// A JSON resource answer: its body on success, else the error it is.
fn json_answer<T: DeserializeOwned>(
    status: StatusCode,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<T> {
    if let Some(error) = service_error(status, headers, body) {
        return Err(error);
    }
    if resource_challenge(status, headers).is_some() {
        return Err(Error::InvalidToken);
    }
    if !status.is_success() {
        tracing::warn!(status = status.as_u16(), "the connector answered an error");
        return Err(match status {
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED => Error::NotFound,
            StatusCode::TOO_MANY_REQUESTS => Error::RateLimited {
                retry_after_secs: retry_after(headers),
            },
            StatusCode::BAD_REQUEST | StatusCode::FORBIDDEN => oauth_error(status, body),
            _ => Error::Unavailable,
        });
    }
    serde_json::from_slice(body).map_err(|_| {
        tracing::warn!(
            status = status.as_u16(),
            "the connector's answer isn't its JSON"
        );
        Error::Unavailable
    })
}

/// The connector's own error, if the answer is marked as one.
pub(crate) fn service_error(status: StatusCode, headers: &HeaderMap, body: &[u8]) -> Option<Error> {
    let marked = headers.get(crate::wire::ERROR_HEADER)?;
    if let Ok(error) = serde_json::from_slice::<ServiceError>(body) {
        let kind = marked.to_str().unwrap_or_default();
        match &error {
            ServiceError::Invalid(message) => tracing::warn!(
                status = status.as_u16(),
                kind,
                message = loggable(message),
                "the connector refused"
            ),
            ServiceError::Unavailable => {
                tracing::warn!(status = status.as_u16(), kind, "the connector failed")
            }
            _ => tracing::info!(status = status.as_u16(), kind, "the connector refused"),
        }
        return Some(match error {
            ServiceError::NotFound => Error::NotFound,
            ServiceError::NeedsReauth(_) => Error::NeedsReauth,
            ServiceError::MissingScope { needed } => Error::MissingScope { needed },
            ServiceError::RateLimited { retry_after_secs } => {
                Error::RateLimited { retry_after_secs }
            }
            ServiceError::Invalid(message) => Error::Invalid(message),
            ServiceError::Unavailable => Error::Unavailable,
        });
    }
    let kind = marked.to_str().unwrap_or_default();
    tracing::warn!(
        status = status.as_u16(),
        kind,
        "a marked answer without an error body"
    );
    Some(match kind {
        "not_found" => Error::NotFound,
        "needs_reauth" => Error::NeedsReauth,
        "missing_scope" => Error::MissingScope { needed: Vec::new() },
        "rate_limited" => Error::RateLimited {
            retry_after_secs: retry_after(headers),
        },
        "invalid" => Error::Invalid(format!("the connector refused the request ({status})")),
        _ => Error::Unavailable,
    })
}

/// `Retry-After` in seconds, else the default.
pub(crate) fn retry_after(headers: &HeaderMap) -> u64 {
    headers
        .get(header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok()?.parse().ok())
        .unwrap_or(DEFAULT_RETRY_AFTER_SECS)
}

/// A request that never got an answer.
pub(crate) fn transport_error(error: reqwest::Error) -> Error {
    tracing::warn!(
        timeout = error.is_timeout(),
        connect = error.is_connect(),
        "the connector could not be reached"
    );
    Error::Unavailable
}

/// A signer that failed: the connector can't be called.
pub(crate) fn sign_error(error: crate::SignError) -> Error {
    tracing::error!(error = %error, "could not sign for the connector");
    Error::Unavailable
}

/// Runs `call` in `span` and records its outcome there.
pub(crate) async fn traced<T>(span: Span, call: impl Future<Output = Result<T>>) -> Result<T> {
    let result = call.instrument(span.clone()).await;
    span.record(
        OUTCOME,
        match &result {
            Ok(_) => "ok",
            Err(error) => error.kind(),
        },
    );
    result
}

#[cfg(test)]
pub(crate) mod test;
