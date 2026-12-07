//! An MCP server and its authorization server: protected-resource metadata
//! (RFC 9728), authorization-server metadata (RFC 8414), dynamic client
//! registration (RFC 7591), Client ID Metadata Documents, and the JSON-RPC
//! endpoint behind Bearer tokens bound to the server (RFC 8707).

use bytes::Bytes;
use connector_core::model::ClientAuth;
use http::Response;
use serde_json::{Value, json};
use url::Url;

use super::api::{misbehaves_on, misbehaving};
use super::profile::{Kind, Mcp};
use super::state::{Client, Dead, GrantKind, State, not_found};
use super::template::{Vars, set_pointer};
use super::{MCP_SESSION_HEADER, McpRegistration, MetadataFetch, Refusal, Seen, wire};

/// The protocol version the server reports.
const PROTOCOL_VERSION: &str = "2026-07-28";
/// How long the vendor says its metadata may be cached.
const CACHE: &str = "max-age=3600";

/// The tool an MCP endpoint answers with the caller's account.
#[derive(Clone, Debug)]
pub(super) struct IdentifyToolSpec {
    pub(super) name: String,
    /// Where the account ID goes in the answer (a JSON pointer).
    pub(super) account_id: String,
    /// Where its label goes.
    pub(super) label: String,
}

impl IdentifyToolSpec {
    /// A definition's `identify.tool`, if it has one.
    pub(super) fn of(identify: &connector_core::provider_def::IdentifyDef) -> Option<Self> {
        identify.tool.as_ref().map(|tool| IdentifyToolSpec {
            name: tool.name.clone(),
            account_id: identify.account_id.clone(),
            label: identify.label.clone(),
        })
    }
}

/// Who an authorized MCP request comes from, for the identify tool.
pub(super) struct Who<'a> {
    pub(super) tool: &'a IdentifyToolSpec,
    pub(super) id: String,
    pub(super) label: String,
}

/// A Client ID Metadata Document an authorize request needs fetched first.
pub(super) struct CimdFetch {
    pub(super) vendor: usize,
    /// The `client_id` as sent: the document's URL.
    pub(super) client_id: String,
    pub(super) url: Url,
    pub(super) fetch: Option<MetadataFetch>,
}

impl State {
    pub(super) fn mcp(&mut self, v: usize, m: &Mcp, seen: &Seen) -> Response<Bytes> {
        let host = seen.url.host_str().unwrap_or_default();
        let path = seen.url.path();
        let get = seen.method == http::Method::GET;
        let post = seen.method == http::Method::POST;
        if let Some((server, _)) = m.server_at(host) {
            let metadata = Mcp::resource_metadata_url(&server);
            if get && seen.url.as_str().split('?').next() == Some(metadata.as_str()) {
                return wire::json_with(
                    200,
                    &[("cache-control", CACHE.into())],
                    &json!({
                        "resource": m.resource_of(&server),
                        "authorization_servers": [m.issuer],
                        "scopes_supported": m.scopes,
                        "bearer_methods_supported": ["header"],
                    }),
                );
            }
            if path == server.path() {
                return if post || seen.method == http::Method::DELETE {
                    self.rpc(v, m, &server, seen)
                } else {
                    wire::json_with(
                        405,
                        &[("allow", "POST".into())],
                        &json!({ "error": "use POST" }),
                    )
                };
            }
            return not_found();
        }
        let rules = self.rules(v);
        match path {
            "/.well-known/oauth-authorization-server" if get => self.as_metadata(m),
            "/authorize" => wire::text(400, "this page is for a browser, not a server"),
            "/token" if post => self.token_endpoint(v, seen, &Vars::new(), &rules),
            "/revoke" if post && m.revocation => self.revoke_endpoint(v, seen, &rules),
            "/userinfo" if get && m.userinfo => self.userinfo(v, seen),
            "/register" if post && m.registration != McpRegistration::Cimd => {
                self.register(v, seen)
            }
            _ => not_found(),
        }
    }

    fn as_metadata(&self, m: &Mcp) -> Response<Bytes> {
        let methods = ["none", "client_secret_basic", "client_secret_post"];
        let mut doc = json!({
            "issuer": m.issuer,
            "authorization_endpoint": m.endpoint("/authorize"),
            "token_endpoint": m.endpoint("/token"),
            "response_types_supported": ["code"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "code_challenge_methods_supported": ["S256"],
            "token_endpoint_auth_methods_supported": methods,
            "authorization_response_iss_parameter_supported": true,
            "scopes_supported": m.scopes,
        });
        if m.userinfo {
            doc["userinfo_endpoint"] = json!(m.endpoint("/userinfo"));
        }
        if m.revocation {
            doc["revocation_endpoint"] = json!(m.endpoint("/revoke"));
            doc["revocation_endpoint_auth_methods_supported"] = json!(methods);
        }
        if m.registration != McpRegistration::Cimd {
            doc["registration_endpoint"] = json!(m.endpoint("/register"));
        }
        if m.registration != McpRegistration::Dcr {
            doc["client_id_metadata_document_supported"] = json!(true);
        }
        wire::json_with(200, &[("cache-control", CACHE.into())], &doc)
    }

    /// RFC 7591 registration.
    fn register(&mut self, v: usize, seen: &Seen) -> Response<Bytes> {
        let refuse = |code: &str, why: &str| {
            wire::json(400, &json!({ "error": code, "error_description": why }))
        };
        if !wire::content_type_is(seen, wire::JSON) {
            return refuse("invalid_client_metadata", "the body must be JSON");
        }
        let Ok(body) = serde_json::from_slice::<Value>(&seen.body) else {
            return refuse("invalid_client_metadata", "the body is not JSON");
        };
        let uris: Option<Vec<String>> =
            body.get("redirect_uris")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                });
        let https = |u: &String| {
            Url::parse(u).is_ok_and(|u| u.scheme() == "https" && u.fragment().is_none())
        };
        let Some(uris) = uris.filter(|u| !u.is_empty() && u.iter().all(https)) else {
            return refuse("invalid_redirect_uri", "redirect_uris must be https URLs");
        };
        let method = body
            .get("token_endpoint_auth_method")
            .and_then(Value::as_str)
            .unwrap_or("client_secret_basic");
        let auth = match method {
            "none" => ClientAuth::None,
            "client_secret_basic" => ClientAuth::Basic,
            "client_secret_post" => ClientAuth::Post,
            _ => {
                return refuse(
                    "invalid_client_metadata",
                    "unsupported token_endpoint_auth_method",
                );
            }
        };
        let grant_types_ok = body
            .get("grant_types")
            .and_then(Value::as_array)
            .is_none_or(|g| g.iter().any(|t| t == "authorization_code"));
        if !grant_types_ok {
            return refuse(
                "invalid_client_metadata",
                "grant_types must include authorization_code",
            );
        }
        let stats = &mut self.vendors[v].stats;
        stats.registrations += 1;
        let id = format!("dcr-client-{}", stats.registrations);
        let secret = (auth != ClientAuth::None).then(|| self.canaries.mint("client_secret"));
        self.vendors[v].clients.push(Client {
            id: id.clone(),
            secret: secret.clone(),
            auth,
            redirect_uris: uris.clone(),
        });
        let mut answer = json!({
            "client_id": id,
            "client_id_issued_at": self.now(),
            "redirect_uris": uris,
            "token_endpoint_auth_method": method,
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
        });
        if let Some(s) = secret {
            answer["client_secret"] = json!(s);
            answer["client_secret_expires_at"] = json!(0);
        }
        if let Some(name) = body.get("client_name") {
            answer["client_name"] = name.clone();
        }
        wire::json(201, &answer)
    }

    /// The JSON-RPC endpoint.
    fn rpc(&mut self, v: usize, m: &Mcp, server: &Url, seen: &Seen) -> Response<Bytes> {
        let metadata = Mcp::resource_metadata_url(server);
        let resource = m.resource_of(server);
        let mut caller = None;
        let challenge = match self.token_grant(v, wire::bearer(seen), &[GrantKind::OAuth]) {
            Ok(g) if self.grants[g].resource.as_deref() == Some(resource.as_str()) => {
                caller = Some(self.grants[g].account);
                None
            }
            Ok(_) | Err(Dead::Unknown | Dead::Expired | Dead::Revoked) => Some(format!(
                r#"Bearer error="invalid_token", resource_metadata="{metadata}""#
            )),
            Err(Dead::Missing) => Some(format!(
                r#"Bearer resource_metadata="{metadata}", scope="{}""#,
                m.scopes.first().map(String::as_str).unwrap_or_default()
            )),
        };
        if let Some(challenge) = challenge {
            self.vendors[v].stats.refused_calls += 1;
            return wire::json_with(
                401,
                &[("www-authenticate", challenge)],
                &json!({ "error": "invalid_token" }),
            );
        }
        self.vendors[v].stats.api_calls += 1;
        if let Some(bad) = &self.vendors[v].misbehave
            && misbehaves_on(bad, seen)
        {
            return misbehaving(bad, Some(&metadata));
        }
        self.mcp_endpoint(v, server.host_str().unwrap_or_default(), seen, caller)
    }

    /// OpenID Connect userinfo for a live token: `sub` and `email`.
    fn userinfo(&mut self, v: usize, seen: &Seen) -> Response<Bytes> {
        match self.token_grant(v, wire::bearer(seen), &[GrantKind::OAuth]) {
            Ok(g) => {
                let account = &self.vendors[v].accounts[self.grants[g].account].spec;
                wire::json(200, &json!({ "sub": account.id, "email": account.label }))
            }
            Err(_) => wire::json(401, &json!({ "error": "invalid_token" })),
        }
    }

    /// The caller's account for vendor `v`'s identify tool, if it has one.
    fn who(&self, v: usize, account: Option<usize>) -> Option<Who<'_>> {
        let tool = self.vendors[v].profile.identify_tool.as_ref()?;
        let spec = &self.vendors[v].accounts[account?].spec;
        Some(Who {
            tool,
            id: spec.id.clone(),
            label: spec.label.clone(),
        })
    }

    /// An authorized request at the MCP endpoint of vendor `v` (on host
    /// `host`): JSON-RPC, through the vendor's sessions when it keeps them
    /// ([`super::Profile::mcp_sessions`]).
    pub(super) fn mcp_endpoint(
        &mut self,
        v: usize,
        host: &str,
        seen: &Seen,
        caller: Option<usize>,
    ) -> Response<Bytes> {
        let answer = |state: &Self| rpc_answer(host, seen, state.who(v, caller).as_ref());
        let not_allowed = || {
            wire::json_with(
                405,
                &[("allow", "POST".into())],
                &json!({ "error": "method_not_allowed" }),
            )
        };
        let vendor = &mut self.vendors[v];
        if !vendor.profile.mcp_sessions {
            return if seen.method == http::Method::POST {
                answer(self)
            } else {
                not_allowed()
            };
        }
        let session = wire::header(seen, MCP_SESSION_HEADER).map(str::to_owned);
        if seen.method == http::Method::DELETE {
            return match session {
                Some(id) if vendor.mcp_sessions.remove(&id).is_some() => {
                    vendor.stats.mcp_sessions_ended += 1;
                    wire::answer(204, &[], wire::JSON, Bytes::new())
                }
                Some(_) => session_refused(404, "Session not found"),
                None => session_refused(400, "Bad Request: No valid session ID provided"),
            };
        }
        if seen.method != http::Method::POST {
            return not_allowed();
        }
        let method = serde_json::from_slice::<Value>(&seen.body)
            .ok()
            .and_then(|r| r.get("method").and_then(Value::as_str).map(str::to_owned));
        let Some(id) = session else {
            if method.as_deref() != Some("initialize") {
                return session_refused(400, "Bad Request: No valid session ID provided");
            }
            vendor.stats.mcp_sessions_opened += 1;
            let id = format!("mcp-session-{}", vendor.stats.mcp_sessions_opened);
            vendor.mcp_sessions.insert(id.clone(), false);
            let answer = answer(self);
            return with_session(answer, &id, wants_sse(seen));
        };
        let Some(ready) = vendor.mcp_sessions.get_mut(&id) else {
            return session_refused(404, "Session not found");
        };
        match method.as_deref() {
            Some("notifications/initialized") => *ready = true,
            Some("initialize") => {
                return session_refused(400, "Bad Request: Server already initialized");
            }
            _ if !*ready => return session_refused(400, "Bad Request: Session not initialized"),
            _ => {}
        }
        answer(self)
    }

    /// The document an authorize request at a CIMD server names by its
    /// `client_id`, if it needs fetching.
    pub(super) fn cimd_needed(&self, url: &Url) -> Option<CimdFetch> {
        let v = self.route_page(url)?;
        let Kind::Mcp(m) = &self.vendors[v].profile.kind else {
            return None;
        };
        if m.registration == McpRegistration::Dcr
            || url.host_str().map(str::to_owned) != m.issuer_host()
            || url.path() != "/authorize"
        {
            return None;
        }
        let client_id = wire::query(url).ok()?.remove("client_id")?;
        let doc_url = Url::parse(&client_id)
            .ok()
            .filter(|u| u.scheme() == "https")?;
        Some(CimdFetch {
            vendor: v,
            client_id,
            url: doc_url,
            fetch: self.metadata.clone(),
        })
    }

    /// Registers the public client a fetched document describes, after the
    /// checks an authorization server makes.
    pub(super) fn learn_cimd(
        &mut self,
        need: &CimdFetch,
        page: &Url,
        doc: Option<Bytes>,
    ) -> Result<(), Refusal> {
        let v = need.vendor;
        if need.fetch.is_some() {
            self.vendors[v].stats.metadata_fetches += 1;
        }
        let doc: Value = doc
            .and_then(|d| serde_json::from_slice(&d).ok())
            .ok_or(Refusal::UnknownClient)?;
        if doc.get("client_id").and_then(Value::as_str) != Some(need.client_id.as_str()) {
            return Err(Refusal::UnknownClient);
        }
        let uris: Vec<String> = doc
            .get("redirect_uris")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let redirect = wire::query(page)
            .ok()
            .and_then(|mut q| q.remove("redirect_uri"));
        if !redirect.is_some_and(|r| uris.contains(&r)) {
            return Err(Refusal::RedirectUriMismatch);
        }
        if doc
            .get("token_endpoint_auth_method")
            .and_then(Value::as_str)
            != Some("none")
        {
            return Err(Refusal::BadRequest(
                "a metadata-document client must be public (token_endpoint_auth_method none)"
                    .into(),
            ));
        }
        let clients = &mut self.vendors[v].clients;
        clients.retain(|c| c.id != need.client_id);
        clients.push(Client {
            id: need.client_id.clone(),
            secret: None,
            auth: ClientAuth::None,
            redirect_uris: uris,
        });
        Ok(())
    }
}

/// A stateful server's refusal of a request outside a live session, as the
/// MCP TypeScript SDK words it.
fn session_refused(status: u16, message: &str) -> Response<Bytes> {
    wire::json(
        status,
        &json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32000, "message": message } }),
    )
}

/// Whether the request takes an SSE answer.
fn wants_sse(seen: &Seen) -> bool {
    wire::header(seen, http::header::ACCEPT.as_str())
        .is_some_and(|a| a.contains("text/event-stream"))
}

/// `answer` naming session `id`, its JSON body sent as one SSE event when
/// `sse`.
fn with_session(answer: Response<Bytes>, id: &str, sse: bool) -> Response<Bytes> {
    let status = answer.status().as_u16();
    let headers = [(MCP_SESSION_HEADER, id.to_owned())];
    if !sse {
        let body = answer.into_body();
        return wire::answer(status, &headers, wire::JSON, body);
    }
    let json = String::from_utf8_lossy(answer.body()).into_owned();
    let event = format!("event: message\ndata: {json}\n\n");
    wire::answer(status, &headers, "text/event-stream", Bytes::from(event))
}

/// The JSON-RPC answer of an MCP server named `host` to an authorized
/// request: `server/discover`/`initialize`, `tools/list`, `tools/call`.
pub(super) fn rpc_answer(host: &str, seen: &Seen, who: Option<&Who<'_>>) -> Response<Bytes> {
    let rpc_error = |id: Value, code: i64, message: &str| {
        wire::json(
            200,
            &json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
        )
    };
    let Ok(req) = serde_json::from_slice::<Value>(&seen.body) else {
        return wire::json(
            400,
            &json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } }),
        );
    };
    let method = req.get("method").and_then(Value::as_str);
    if req.get("jsonrpc").and_then(Value::as_str) != Some("2.0") || method.is_none() {
        return wire::json(
            400,
            &json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32600, "message": "Invalid Request" } }),
        );
    }
    let Some(id) = req.get("id").cloned() else {
        return wire::answer(202, &[], wire::JSON, Bytes::new());
    };
    let called = req.pointer("/params/name").and_then(Value::as_str);
    let identify = who.filter(|w| called == Some(w.tool.name.as_str()));
    let result = match (method.unwrap_or_default(), identify) {
        ("server/discover" | "initialize", _) => json!({
            "protocolVersion": PROTOCOL_VERSION,
            "serverInfo": { "name": host, "version": "1.0.0" },
            "capabilities": { "tools": {} },
        }),
        ("tools/list", _) => json!({ "tools": [{
            "name": "echo",
            "description": "Echoes its arguments",
            "inputSchema": { "type": "object" },
        }]}),
        ("tools/call", Some(who)) => {
            let mut data = json!({});
            set_pointer(&mut data, &who.tool.label, json!(who.label));
            set_pointer(&mut data, &who.tool.account_id, json!(who.id));
            json!({ "content": [{ "type": "text", "text": data.to_string() }], "isError": false })
        }
        ("tools/call", None) => {
            let args = req
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or(json!({}));
            json!({ "content": [{ "type": "text", "text": args.to_string() }], "isError": false })
        }
        _ => return rpc_error(id, -32601, "Method not found"),
    };
    wire::json(
        200,
        &json!({ "jsonrpc": "2.0", "id": id, "result": result }),
    )
}
