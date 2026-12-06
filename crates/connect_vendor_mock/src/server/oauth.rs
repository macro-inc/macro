//! The vendor's OAuth server: registration (RFC 7591), authorization and
//! consent, the token endpoint (RFC 6749, RFC 7636), revocation (RFC 7009).

use std::time::Duration;

use axum::{http::header, response::Response};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};
use url::{Url, form_urlencoded};

use super::{
    Fault,
    http::{self, Incoming, param},
    state::{CODE_LIFETIME, Challenge, Client, Code, Rotated, State, secret, to_json},
};
use crate::profile::{
    AUTH_METHODS, ErrorStyle, Granted, Refresh, RegistrationKind, ResponseFormat, ScopeInResponse,
};

/// An authorization request, checked.
pub(crate) enum Authorization {
    /// The vendor shows an error page: it can't trust the redirect URI.
    Page {
        error: &'static str,
        description: &'static str,
    },
    /// The request is bad; the vendor redirects back with the error.
    Rejected(String),
    /// The vendor shows its consent screen.
    Consent(Pending),
}

/// An authorization request waiting on the user.
pub(crate) struct Pending {
    client_id: String,
    redirect_uri: String,
    state: Option<String>,
    scopes: Vec<String>,
    challenge: Option<Challenge>,
}

/// What the user does at the consent screen.
pub(crate) enum Decision<'a> {
    Grant(Option<&'a [&'a str]>),
    Deny,
}

/// The vendor user who consents when a test names none.
pub(crate) const DEFAULT_USER: &str = "mock-user";

/// A token-endpoint failure, by RFC 6749 5.2 code.
struct Failure {
    code: &'static str,
    description: &'static str,
}

fn failure<T>(code: &'static str, description: &'static str) -> Result<T, Failure> {
    Err(Failure { code, description })
}

/// What a token request authenticated its client with.
struct Presented {
    client_id: Option<String>,
    secret: Option<String>,
    method: &'static str,
}

impl Presented {
    fn read(request: &Incoming, params: &[(String, String)]) -> Self {
        let client_id = param(params, "client_id").map(str::to_owned);
        if let Some((id, secret)) = request.basic() {
            return Self {
                client_id: Some(id),
                secret: Some(secret),
                method: "client_secret_basic",
            };
        }
        match param(params, "client_secret") {
            Some(secret) => Self {
                client_id,
                secret: Some(secret.to_owned()),
                method: "client_secret_post",
            },
            None => Self {
                client_id,
                secret: None,
                method: "none",
            },
        }
    }
}

struct Issued {
    access_token: String,
    refresh_token: Option<String>,
    grant: usize,
}

impl State {
    pub fn register(&mut self, request: &Incoming) -> Response {
        let invalid = |error: &str, description: String| {
            http::json(
                400,
                &json!({"error": error, "error_description": description}),
            )
        };
        let Ok(Value::Object(metadata)) = serde_json::from_slice::<Value>(&request.body) else {
            return invalid(
                "invalid_client_metadata",
                "the body is not a JSON object".to_owned(),
            );
        };
        let absent = |field: &str| match metadata.get(field) {
            None | Some(Value::Null) => true,
            Some(Value::String(text)) => text.is_empty(),
            Some(Value::Array(values)) => values.is_empty(),
            Some(_) => false,
        };
        if let Some(field) = self
            .profile
            .registration
            .dcr_required_fields
            .iter()
            .find(|field| absent(field))
        {
            return invalid("invalid_client_metadata", format!("{field} is required"));
        }
        let redirect_uris: Option<Vec<String>> = metadata
            .get("redirect_uris")
            .and_then(Value::as_array)
            .filter(|uris| !uris.is_empty())
            .and_then(|uris| {
                uris.iter()
                    .map(|uri| uri.as_str().map(str::to_owned))
                    .collect()
            });
        let Some(redirect_uris) = redirect_uris else {
            return invalid(
                "invalid_redirect_uri",
                "redirect_uris is required".to_owned(),
            );
        };
        if let Some(uri) = redirect_uris.iter().find(|uri| !valid_redirect_uri(uri)) {
            return invalid(
                "invalid_redirect_uri",
                format!("{uri} is not an https or loopback URI"),
            );
        }
        // RFC 7591 section 2: the default when the client names none.
        let method = match metadata.get("token_endpoint_auth_method") {
            None => "client_secret_basic",
            Some(method) => method.as_str().unwrap_or_default(),
        };
        let accepted = &self.profile.registration.token_endpoint_auth_methods;
        if !AUTH_METHODS.contains(&method) || !accepted.iter().any(|accepted| accepted == method) {
            return invalid(
                "invalid_client_metadata",
                format!("token_endpoint_auth_method {method:?} is not supported"),
            );
        }

        let client_id = secret("mock-client");
        let client_secret = (method != "none").then(|| secret("mock-secret"));
        let mut registered = metadata.clone();
        registered.insert("client_id".to_owned(), json!(client_id));
        registered.insert("client_id_issued_at".to_owned(), json!(self.now.as_secs()));
        registered.insert("token_endpoint_auth_method".to_owned(), json!(method));
        if let Some(grant_types) = &self.profile.registration.registered_grant_types {
            registered.insert("grant_types".to_owned(), json!(grant_types));
        }
        if let Some(client_secret) = &client_secret {
            registered.insert("client_secret".to_owned(), json!(client_secret));
            registered.insert("client_secret_expires_at".to_owned(), json!(0));
        }
        self.clients.insert(
            client_id,
            Client {
                secret: client_secret,
                redirect_uris: Some(redirect_uris),
                dynamic: true,
                cimd: false,
            },
        );
        self.recorded.registrations += 1;
        http::json(201, &Value::Object(registered))
    }

    /// `GET` keeps the existing redirect and error-page checks, then renders
    /// a form that posts to the same URL so browser consent uses `answer`.
    pub fn authorize(&mut self, request: &Incoming) -> Response {
        match self.check_authorization(&request.query) {
            Authorization::Page { error, description } => http::json(
                400,
                &json!({"error": error, "error_description": description}),
            ),
            Authorization::Rejected(redirect) => {
                let mut response = http::empty(302);
                http::set_header(&mut response, header::LOCATION, &redirect);
                response
            }
            Authorization::Consent(pending) => http::body(
                200,
                "text/html; charset=utf-8",
                format!(
                    "<!doctype html><meta charset=\"utf-8\"><title>Authorize</title><h1>Authorize {}</h1><p>Requested scopes: {}</p><form method=\"post\" action=\"{}\"><button name=\"decision\" value=\"allow\">Allow</button><button name=\"decision\" value=\"deny\">Deny</button></form>",
                    escape_html(&self.profile.app),
                    escape_html(&pending.scopes.join(" ")),
                    escape_html(&authorization_url(
                        &self.site.authorization_url,
                        &request.query
                    )),
                ),
            ),
        }
    }

    pub fn submit_consent(&mut self, request: &Incoming) -> Response {
        let params = http::parse_form(&request.body);
        let decision = match param(&params, "decision") {
            Some("allow") => Decision::Grant(None),
            Some("deny") => Decision::Deny,
            _ => return http::empty(400),
        };
        let url = authorization_url(&self.site.authorization_url, &request.query);
        match self.answer(&url, decision, DEFAULT_USER) {
            Ok(redirect) => {
                let mut response = http::empty(303);
                http::set_header(&mut response, header::LOCATION, &redirect);
                response
            }
            Err(reason) => http::json(400, &json!({"error": reason})),
        }
    }

    pub fn check_authorization(&mut self, params: &[(String, String)]) -> Authorization {
        self.forget_clients_if_armed();
        let Some(client_id) = param(params, "client_id") else {
            return Authorization::Page {
                error: "invalid_request",
                description: "client_id is required",
            };
        };
        if !self.clients.contains_key(client_id) {
            // A CIMD vendor would fetch the document at this URL. Tests have
            // no outside network, so the mock takes the URL's word for it.
            let cimd = self.profile.registration.kind == RegistrationKind::Cimd
                && !self.profile.registration.reject_unlisted_cimd
                && is_metadata_document_url(client_id);
            if !cimd {
                return Authorization::Page {
                    error: "invalid_client",
                    description: if self.profile.registration.reject_unlisted_cimd
                        && is_metadata_document_url(client_id)
                    {
                        "Invalid Authorization Request: No such client"
                    } else {
                        "Unknown client"
                    },
                };
            }
            self.clients.insert(
                client_id.to_owned(),
                Client {
                    secret: None,
                    redirect_uris: None,
                    dynamic: false,
                    cimd: true,
                },
            );
        }
        let Some(redirect_uri) = param(params, "redirect_uri") else {
            return Authorization::Page {
                error: "invalid_request",
                description: "redirect_uri is required",
            };
        };
        let registered = self.clients[client_id]
            .redirect_uris
            .as_ref()
            .is_none_or(|uris| uris.iter().any(|uri| uri == redirect_uri));
        if !registered || !valid_redirect_uri(redirect_uri) {
            return Authorization::Page {
                error: "invalid_request",
                description: "redirect_uri mismatch",
            };
        }

        let state = param(params, "state").map(str::to_owned);
        let reject = |error: &str, description: &str| {
            Authorization::Rejected(self.redirect(
                redirect_uri,
                state.as_deref(),
                &[("error", error), ("error_description", description)],
            ))
        };
        if param(params, "response_type") != Some("code") {
            return reject("unsupported_response_type", "response_type must be code");
        }
        let advertised = &self.site.pkce_methods;
        let challenge = match param(params, "code_challenge") {
            // An API connector's flow is a confidential client's, without PKCE.
            None if advertised.iter().any(|method| method == "S256")
                && !self.profile.discovery.api_only =>
            {
                return reject("invalid_request", "code_challenge is required");
            }
            None => None,
            Some(value) => {
                // RFC 7636 4.3: `plain` when the request names no method.
                let method = param(params, "code_challenge_method").unwrap_or("plain");
                let supported = match advertised.as_slice() {
                    [] => method == "S256",
                    advertised => advertised.iter().any(|advertised| advertised == method),
                };
                if !supported || !matches!(method, "S256" | "plain") {
                    return reject("invalid_request", "code_challenge_method is not supported");
                }
                Some(Challenge {
                    value: value.to_owned(),
                    s256: method == "S256",
                })
            }
        };
        Authorization::Consent(Pending {
            client_id: client_id.to_owned(),
            redirect_uri: redirect_uri.to_owned(),
            state,
            // Some vendors' docs separate scopes with commas (Linear, Slack).
            scopes: param(params, &self.profile.scopes.requested_in)
                .unwrap_or_default()
                .split(|ch: char| ch.is_whitespace() || ch == ',')
                .filter(|scope| !scope.is_empty())
                .map(str::to_owned)
                .collect(),
            challenge,
        })
    }

    /// `user` answers the consent screen for `authorization_url`. `Ok` is
    /// the redirect back to the client; `Err` says why the vendor showed an
    /// error page instead.
    pub fn answer(
        &mut self,
        authorization_url: &str,
        decision: Decision<'_>,
        user: &str,
    ) -> Result<String, String> {
        let url = Url::parse(authorization_url)
            .map_err(|error| format!("{authorization_url} is not a URL: {error}"))?;
        if !self.site.is_authorization_endpoint(&url) {
            // Without the query: it can carry a state or a challenge.
            return Err(format!(
                "{}{} is not this vendor's authorization endpoint, {}",
                url.origin().ascii_serialization(),
                url.path(),
                self.site.authorization_url
            ));
        }
        let params: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        let pending = match self.check_authorization(&params) {
            Authorization::Page { error, description } => {
                return Err(format!("{error}: {description}"));
            }
            Authorization::Rejected(redirect) => return Ok(redirect),
            Authorization::Consent(pending) => pending,
        };
        self.recorded.authorizations += 1;
        self.recorded
            .requested_scopes
            .insert(0, pending.scopes.join(" "));

        let narrows = self.profile.scopes.granted == Granted::UserMayNarrow;
        let mut scopes = match decision {
            Decision::Deny => return Ok(self.denied(&pending)),
            Decision::Grant(Some([])) if narrows => return Ok(self.denied(&pending)),
            Decision::Grant(Some(granted)) if narrows => pending
                .scopes
                .iter()
                .filter(|scope| granted.contains(&scope.as_str()))
                .cloned()
                .collect(),
            Decision::Grant(_) => pending.scopes.clone(),
        };
        for added in &self.profile.scopes.always_added {
            if !scopes.contains(added) {
                scopes.push(added.clone());
            }
        }

        self.revoke_existing_grants(&pending.client_id, user, &pending.redirect_uri);
        let code = secret("mock-code");
        let redirect = self.redirect(
            &pending.redirect_uri,
            pending.state.as_deref(),
            &[("code", &code)],
        );
        self.codes.insert(
            code,
            Code {
                client_id: pending.client_id,
                user: user.to_owned(),
                redirect_uri: pending.redirect_uri,
                scopes,
                challenge: pending.challenge,
                expires_at: self.now + CODE_LIFETIME,
                redeemed: None,
            },
        );
        Ok(redirect)
    }

    fn denied(&self, pending: &Pending) -> String {
        self.redirect(
            &pending.redirect_uri,
            pending.state.as_deref(),
            &[("error", "access_denied")],
        )
    }

    /// The redirect back to the client: `fields`, then `state` as sent, and
    /// `iss` when the vendor advertises it.
    fn redirect(&self, redirect_uri: &str, state: Option<&str>, fields: &[(&str, &str)]) -> String {
        let mut url = Url::parse(redirect_uri).expect("the redirect URI was checked");
        {
            let mut query = url.query_pairs_mut();
            query.extend_pairs(fields);
            if let Some(state) = state {
                query.append_pair("state", state);
            }
            if let Some(issuer) = &self.site.response_issuer {
                query.append_pair("iss", issuer);
            }
        }
        url.into()
    }

    pub fn token(&mut self, request: &Incoming, params: &[(String, String)]) -> Response {
        let grant_type = param(params, "grant_type").unwrap_or_default();
        let presented = Presented::read(request, params);
        self.recorded
            .token_requests
            .push((grant_type.to_owned(), presented.method.to_owned()));

        let fault = self.take_fault(|fault| {
            matches!(
                fault,
                Fault::TokenError(_) | Fault::TokenUnavailable(_) | Fault::RawTokenResponse { .. }
            )
        });
        match fault {
            Some(Fault::TokenError(code)) => {
                return self.token_error(&code, "The mock was told to fail", request);
            }
            Some(Fault::TokenUnavailable(status)) => {
                return http::body(status, "text/plain", "The vendor is unavailable");
            }
            Some(Fault::RawTokenResponse {
                status,
                content_type,
                body,
            }) => return http::body(status, &content_type, body),
            _ => {}
        }
        self.forget_clients_if_armed();
        self.revoke_all_if_armed();

        let issued = match grant_type {
            "authorization_code" => self.exchange(params, &presented),
            "refresh_token" => self.refresh(params, &presented),
            "" => failure("invalid_request", "grant_type is required"),
            _ => failure("unsupported_grant_type", "Unsupported grant type"),
        };
        match issued {
            Ok(issued) => self.token_response(&issued, request),
            Err(Failure { code, description }) => {
                // A refresh from an unknown client with an unknown token: some vendors
                // look at the token first, as their recording shows.
                let unknown_token = param(params, "refresh_token")
                    .is_none_or(|token| !self.refresh_tokens.contains_key(token));
                match &self.profile.token.unknown_client_refresh {
                    Some(recorded)
                        if grant_type == "refresh_token"
                            && code == "invalid_client"
                            && unknown_token =>
                    {
                        self.token_error(recorded, description, request)
                    }
                    _ => self.token_error(code, description, request),
                }
            }
        }
    }

    /// Checks the client's credentials against what the vendor's token
    /// endpoint accepts. The client's id.
    fn authenticate(&self, presented: &Presented) -> Result<String, Failure> {
        let accepted = &self.profile.registration.token_endpoint_auth_methods;
        let confidential = &self.profile.registration.confidential_client_auth_methods;
        let unlisted_public =
            self.profile.registration.accepts_unlisted_public_client && presented.method == "none";
        if !accepted.iter().any(|method| method == presented.method)
            && !confidential.iter().any(|method| method == presented.method)
            && !unlisted_public
        {
            return failure(
                "invalid_client",
                "Client authentication method not supported",
            );
        }
        let Some(client_id) = &presented.client_id else {
            return failure("invalid_client", "client_id is required");
        };
        let Some(client) = self.clients.get(client_id) else {
            return failure("invalid_client", "Unknown client");
        };
        if client.secret != presented.secret {
            return failure("invalid_client", "Client authentication failed");
        }
        Ok(client_id.clone())
    }

    fn exchange(
        &mut self,
        params: &[(String, String)],
        presented: &Presented,
    ) -> Result<Issued, Failure> {
        let client_id = self.authenticate(presented)?;
        let Some(code_value) = param(params, "code") else {
            return failure("invalid_request", "code is required");
        };
        let Some(code) = self.codes.get(code_value) else {
            return failure("invalid_grant", "Unknown authorization code");
        };
        if code.client_id != client_id {
            return failure("invalid_grant", "The code was issued to another client");
        }
        if let Some(grant) = code.redeemed {
            // RFC 6749 4.1.2: a second use revokes what the first was given.
            self.grants[grant].revoked = true;
            return failure("invalid_grant", "The authorization code was already used");
        }
        if self.now >= code.expires_at {
            return failure("invalid_grant", "The authorization code expired");
        }
        if param(params, "redirect_uri") != Some(code.redirect_uri.as_str()) {
            return failure("invalid_grant", "redirect_uri does not match the request's");
        }
        if let Some(challenge) = &code.challenge {
            let Some(verifier) = param(params, "code_verifier") else {
                return failure("invalid_request", "code_verifier is required");
            };
            let computed = if challenge.s256 {
                URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
            } else {
                verifier.to_owned()
            };
            if computed != challenge.value {
                return failure(
                    "invalid_grant",
                    "code_verifier does not match the challenge",
                );
            }
        }

        let refreshable = self.profile.token.refresh != Refresh::None
            && self
                .profile
                .token
                .refresh_requires_scope
                .as_ref()
                .is_none_or(|scope| code.scopes.contains(scope));
        let Some(grant) = self.new_grant(code_value) else {
            return failure("invalid_grant", "Unknown authorization code");
        };
        if let Some(code) = self.codes.get_mut(code_value) {
            code.redeemed = Some(grant);
        }
        self.recorded.code_exchanges += 1;
        Ok(Issued {
            access_token: self.issue_access_token(grant),
            refresh_token: refreshable.then(|| self.issue_refresh_token(grant)),
            grant,
        })
    }

    fn refresh(
        &mut self,
        params: &[(String, String)],
        presented: &Presented,
    ) -> Result<Issued, Failure> {
        let client_id = self.authenticate(presented)?;
        let Some(presented_token) = param(params, "refresh_token") else {
            return failure("invalid_request", "refresh_token is required");
        };
        let Some(token) = self.refresh_tokens.get(presented_token) else {
            return failure("invalid_grant", "Unknown refresh token");
        };
        let grant = token.grant;
        if self.grants[grant].client_id != client_id {
            return failure(
                "invalid_grant",
                "The refresh token was issued to another client",
            );
        }
        if self.grants[grant].revoked {
            return failure("invalid_grant", "The grant was revoked");
        }
        if token.expires_at.is_some_and(|at| self.now >= at) {
            return failure("invalid_grant", "The refresh token expired");
        }

        let refresh_token = match (&token.rotated, self.profile.token.refresh) {
            // Inside the grace window the old token still works, and answers
            // with the token that replaced it.
            (Some(Rotated { at, successor }), _) => {
                let grace = Duration::from_secs(self.profile.token.rotation_grace_seconds);
                if self.now - *at >= grace {
                    self.grants[grant].revoked = true;
                    return failure("invalid_grant", "The refresh token was already used");
                }
                Some(successor.clone())
            }
            (None, Refresh::Rotating) => {
                let successor = self.issue_refresh_token(grant);
                if let Some(token) = self.refresh_tokens.get_mut(presented_token) {
                    token.rotated = Some(Rotated {
                        at: self.now,
                        successor: successor.clone(),
                    });
                }
                Some(successor)
            }
            // The response carries no refresh token: the client keeps its own.
            (None, _) => None,
        };
        self.recorded.refreshes += 1;
        Ok(Issued {
            access_token: self.issue_access_token(grant),
            refresh_token,
            grant,
        })
    }

    fn token_response(&self, issued: &Issued, request: &Incoming) -> Response {
        let token = &self.profile.token;
        let mut body = Map::new();
        body.insert("access_token".to_owned(), json!(issued.access_token));
        body.insert("token_type".to_owned(), json!("Bearer"));
        if let Some(lifetime) = token.access_token_lifetime_seconds {
            body.insert("expires_in".to_owned(), json!(lifetime));
        }
        if let Some(refresh_token) = &issued.refresh_token {
            body.insert("refresh_token".to_owned(), json!(refresh_token));
        }
        let scopes = &self.grants[issued.grant].scopes;
        match token.scope_in_response {
            ScopeInResponse::Omitted => {}
            ScopeInResponse::SpaceSeparated => {
                body.insert("scope".to_owned(), json!(scopes.join(" ")));
            }
            ScopeInResponse::CommaSeparated => {
                body.insert("scope".to_owned(), json!(scopes.join(",")));
            }
        }
        // The vendor's own fields win, so a profile can also restate one of
        // the above its vendor's way.
        let mut extra: Map<String, Value> = token
            .extra_fields
            .iter()
            .map(|(name, value)| (name.clone(), to_json(value)))
            .collect();
        let body = match &token.grant_under {
            Some(name) => {
                if let Some(Value::Object(fields)) = extra.remove(name) {
                    body.extend(fields);
                }
                extra.insert(name.clone(), Value::Object(body));
                extra
            }
            None => {
                body.extend(extra);
                body
            }
        };
        self.token_body(200, &Value::Object(body), request)
    }

    /// The vendor's recorded answer for `code`, or one in its error style
    /// when the profile records none.
    fn token_error(&self, code: &str, description: &str, request: &Incoming) -> Response {
        let token = &self.profile.token;
        if let Some(recorded) = token.errors.get(code) {
            return self.token_body(recorded.status, &to_json(&recorded.body), request);
        }
        let (status, body) = match token.error_style {
            ErrorStyle::Rfc6749 => {
                let status = match code {
                    "invalid_client" => 401,
                    "server_error" => 500,
                    "temporarily_unavailable" => 503,
                    _ => 400,
                };
                (
                    status,
                    json!({"error": code, "error_description": description}),
                )
            }
            ErrorStyle::OkFalse => (200, json!({"ok": false, "error": code})),
            ErrorStyle::ErrorWith200 => (
                200,
                json!({"error": code, "error_description": description}),
            ),
        };
        self.token_body(status, &body, request)
    }

    fn token_body(&self, status: u16, body: &Value, request: &Incoming) -> Response {
        let form = self.profile.token.response_format == ResponseFormat::FormUnlessAcceptJson
            && !request.accepts_json();
        let mut response = match body.as_object().filter(|_| form) {
            Some(fields) => {
                let mut encoded = form_urlencoded::Serializer::new(String::new());
                for (name, value) in fields {
                    match value {
                        Value::String(text) => encoded.append_pair(name, text),
                        other => encoded.append_pair(name, &other.to_string()),
                    };
                }
                http::body(
                    status,
                    "application/x-www-form-urlencoded; charset=utf-8",
                    encoded.finish(),
                )
            }
            None => http::recorded(status, body),
        };
        // RFC 6749 5.1: token responses are never cached.
        http::set_header(&mut response, header::CACHE_CONTROL, "no-store");
        response
    }

    /// RFC 7009: revokes the grant a token belongs to. An unknown token is
    /// not an error.
    pub fn revoke(&mut self, params: &[(String, String)]) -> Response {
        let Some(token) = param(params, "token") else {
            return http::json(
                400,
                &json!({"error": "invalid_request", "error_description": "token is required"}),
            );
        };
        self.recorded.revocations += 1;
        let grant = match self.refresh_tokens.get(token) {
            Some(refresh) => Some(refresh.grant),
            None => self.access_tokens.get(token).map(|access| access.grant),
        };
        if let Some(grant) = grant {
            self.grants[grant].revoked = true;
        }
        http::empty(200)
    }
}

fn authorization_url(base: &str, params: &[(String, String)]) -> String {
    let mut url = Url::parse(base).expect("a loaded profile has a valid authorization URL");
    {
        let mut query = url.query_pairs_mut();
        for (name, value) in params {
            query.append_pair(name, value);
        }
    }
    url.into()
}

fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// A redirect URI a vendor would register: https, or http on loopback.
fn valid_redirect_uri(uri: &str) -> bool {
    let Ok(url) = Url::parse(uri) else {
        return false;
    };
    let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    url.fragment().is_none()
        && match url.scheme() {
            "https" => url.host_str().is_some(),
            "http" => loopback,
            _ => false,
        }
}

/// A Client ID Metadata Document URL: https, with a path. Loopback http
/// passes too, as it does for redirect URIs, so a Connect running on
/// localhost (`connect/tooling/local.sh`) can consent at a CIMD vendor's mock.
fn is_metadata_document_url(client_id: &str) -> bool {
    Url::parse(client_id).is_ok_and(|url| {
        let secure = match url.scheme() {
            "https" => true,
            "http" => matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")),
            _ => false,
        };
        secure && url.path() != "/" && url.fragment().is_none()
    })
}

#[cfg(test)]
mod test {
    use super::{is_metadata_document_url, valid_redirect_uri};

    #[test]
    fn redirect_uris_are_https_or_loopback_http() {
        for uri in [
            "https://connect.example/v1/oauth/callback",
            "http://127.0.0.1:8080/callback",
            "http://localhost/callback",
        ] {
            assert!(valid_redirect_uri(uri), "{uri}");
        }
        for uri in [
            "http://connect.example/callback",
            "https://connect.example/callback#fragment",
            "javascript:alert(1)",
            "/callback",
        ] {
            assert!(!valid_redirect_uri(uri), "{uri}");
        }
    }

    #[test]
    fn a_metadata_document_client_id_is_an_https_or_loopback_url_with_a_path() {
        for client_id in [
            "https://connect.example/oauth/client.json",
            "http://localhost:8080/v1/oauth/client-metadata.json",
            "http://127.0.0.1:8080/v1/oauth/client-metadata.json",
        ] {
            assert!(is_metadata_document_url(client_id), "{client_id}");
        }
        for client_id in [
            "https://connect.example",
            "http://connect.example/client.json",
            "http://localhost:8080/",
            "mock-client-1",
        ] {
            assert!(!is_metadata_document_url(client_id), "{client_id}");
        }
    }
}
