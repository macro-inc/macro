//! The vendor's API: who a call is from, whether its credential is live and
//! good on this host, required headers, misbehaviour, identify answers.

use std::sync::Arc;

use bytes::Bytes;
use http::Response;
use serde_json::{Value, json};

use super::Profile;
use super::profile::{Api, ApiAuth, DeadStyle, FormCred, Kind};
use super::state::{Dead, GrantKind, State};
use super::template::{Vars, set_pointer};
use super::{Misbehave, Seen, wire};

/// A body asked for with `?size=N` is at most this big.
const MAX_SIZE: usize = 1 << 20;

impl State {
    pub(super) fn api(
        &mut self,
        v: usize,
        api: &Api,
        seen: &Seen,
        scope: &Vars,
        rest: &str,
    ) -> Response<Bytes> {
        let profile = Arc::clone(&self.vendors[v].profile);
        let basic = matches!(api.auth, ApiAuth::Basic);
        let account = match self.caller(v, &profile, api, seen) {
            Ok(a) if scope.is_empty() || self.account_for(v, scope) == Some(a) => a,
            Ok(_) => {
                self.vendors[v].stats.refused_calls += 1;
                return dead(profile.dead, basic, Dead::Unknown);
            }
            Err(why) => {
                self.vendors[v].stats.refused_calls += 1;
                return dead(profile.dead, basic, why);
            }
        };
        for (name, want) in &api.headers {
            if wire::header(seen, name) != Some(want.as_str()) {
                self.vendors[v].stats.refused_calls += 1;
                return wire::json(
                    400,
                    &json!({ "error": "missing_header", "header": name, "expected": want }),
                );
            }
        }
        self.vendors[v].stats.api_calls += 1;
        if let Some(m) = &self.vendors[v].misbehave
            && misbehaves_on(m, seen)
        {
            return misbehaving(m, None);
        }
        if let Some(endpoint) = &api.mcp_endpoint
            && rest == endpoint.as_str()
        {
            return self.mcp_endpoint(
                v,
                seen.url.host_str().unwrap_or_default(),
                seen,
                Some(account),
            );
        }
        let acct = &self.vendors[v].accounts[account];
        if let Some(id) = &api.identify
            && seen.method == id.method
            && id.path.matches(rest, &mut Vars::new())
        {
            let mut body = json!({});
            if profile.dead == DeadStyle::SlackOkFalse {
                body["ok"] = json!(true);
            }
            // The label first, so the account ID wins where they share a pointer.
            set_pointer(&mut body, &id.label, json!(acct.spec.label));
            set_pointer(&mut body, &id.account_id, json!(acct.spec.id));
            for (key, pointer) in &id.config {
                if let Some(value) = acct.config.get(key) {
                    set_pointer(&mut body, pointer, json!(value));
                }
            }
            return wire::json(200, &body);
        }
        let size = wire::query(&seen.url)
            .ok()
            .and_then(|q| q.get("size").and_then(|s| s.parse::<usize>().ok()));
        if let Some(n) = size.filter(|n| *n <= MAX_SIZE) {
            let body: Vec<u8> = b"0123456789".iter().copied().cycle().take(n).collect();
            return wire::answer(200, &[], "application/octet-stream", Bytes::from(body));
        }
        // The query echoed without the credential, so an answer never
        // carries a secret back.
        let auth_param = match &api.auth {
            ApiAuth::Query(name) => Some(name.as_str()),
            _ => None,
        };
        let query: Vec<(String, String)> = seen
            .url
            .query_pairs()
            .into_owned()
            .filter(|(k, _)| Some(k.as_str()) != auth_param)
            .collect();
        let query = (!query.is_empty()).then(|| {
            url::form_urlencoded::Serializer::new(String::new())
                .extend_pairs(query)
                .finish()
        });
        wire::json(
            200,
            &json!({
                "ok": true,
                "account": acct.spec.id,
                "method": seen.method.as_str(),
                "path": rest,
                "query": query,
            }),
        )
    }

    /// The account a call's credential belongs to.
    fn caller(&self, v: usize, profile: &Profile, api: &Api, seen: &Seen) -> Result<usize, Dead> {
        let raw: Option<String> = match &api.auth {
            ApiAuth::Bearer => wire::bearer(seen).map(str::to_owned),
            ApiAuth::Header {
                name,
                prefix,
                suffix,
            } => wire::header(seen, name)
                .and_then(|h| h.strip_prefix(prefix.as_str()))
                .and_then(|h| h.strip_suffix(suffix.as_str()))
                .filter(|t| !t.is_empty())
                .map(str::to_owned),
            ApiAuth::Query(name) => wire::query(&seen.url).ok().and_then(|mut q| q.remove(name)),
            ApiAuth::Basic => None,
        };
        let by_token = |kinds: &[GrantKind]| {
            self.token_grant(v, raw.as_deref(), kinds)
                .map(|g| self.grants[g].account)
        };
        let accounts = &self.vendors[v].accounts;
        match &profile.kind {
            Kind::OAuth(_) | Kind::Mcp(_) => by_token(&[GrantKind::OAuth]),
            Kind::App(_) => by_token(&[GrantKind::Installation]),
            Kind::Form(f) => match &f.credential {
                FormCred::ClientCredentials(_) => by_token(&[GrantKind::ClientCredentials]),
                FormCred::Key(field) => {
                    let key = if matches!(api.auth, ApiAuth::Basic) {
                        wire::basic(seen)
                            .filter(|(_, pass)| pass.is_empty())
                            .map(|(user, _)| user)
                    } else {
                        raw
                    };
                    let key = key.ok_or(Dead::Missing)?;
                    accounts
                        .iter()
                        .position(|a| a.typed.get(field) == Some(&key))
                        .ok_or(Dead::Unknown)
                }
                FormCred::Basic => {
                    let (user, pass) = wire::basic(seen).ok_or(Dead::Missing)?;
                    accounts
                        .iter()
                        .position(|a| {
                            a.typed.get("username") == Some(&user)
                                && a.typed.get("password") == Some(&pass)
                        })
                        .ok_or(Dead::Unknown)
                }
            },
            Kind::Site => Err(Dead::Unknown),
        }
    }
}

/// How the API says a credential is no good.
pub(super) fn dead(style: DeadStyle, basic: bool, why: Dead) -> Response<Bytes> {
    let (slack_code, description) = match why {
        Dead::Missing => ("not_authed", "no credential"),
        Dead::Unknown => ("invalid_auth", "the credential is not valid here"),
        Dead::Expired => ("token_expired", "the token expired"),
        Dead::Revoked => ("token_revoked", "the token was revoked"),
    };
    match style {
        DeadStyle::SlackOkFalse => wire::json(200, &json!({ "ok": false, "error": slack_code })),
        DeadStyle::Status401 => {
            let challenge = match (basic, why) {
                (true, _) => r#"Basic realm="api""#.to_owned(),
                (false, Dead::Missing) => r#"Bearer realm="api""#.to_owned(),
                (false, _) => {
                    format!(r#"Bearer error="invalid_token", error_description="{description}""#)
                }
            };
            wire::json_with(
                401,
                &[("www-authenticate", challenge)],
                &json!({ "error": "invalid_token", "error_description": description }),
            )
        }
    }
}

/// Whether misbehaviour `m` touches the request `seen`.
pub(super) fn misbehaves_on(m: &Misbehave, seen: &Seen) -> bool {
    match m {
        Misbehave::UnauthorizedOn(method) => seen.method == *method,
        _ => true,
    }
}

/// What an API call answers while the vendor misbehaves. `resource_metadata`
/// goes on MCP challenges.
pub(super) fn misbehaving(m: &Misbehave, resource_metadata: Option<&str>) -> Response<Bytes> {
    let with_metadata = |challenge: String| match resource_metadata {
        Some(url) => format!(r#"{challenge}, resource_metadata="{url}""#),
        None => challenge,
    };
    match m {
        Misbehave::SlackOkFalse(code) => {
            let mut body = json!({ "ok": false, "error": code });
            if code == "missing_scope" {
                body["needed"] = Value::String(String::new());
            }
            wire::json_with(200, &[("retry-after", "30".into())], &body)
        }
        Misbehave::GoogleRateLimit => wire::json(
            403,
            &json!({ "error": {
                "code": 403,
                "message": "Rate Limit Exceeded",
                "errors": [{
                    "domain": "usageLimits",
                    "reason": "rateLimitExceeded",
                    "message": "Rate Limit Exceeded",
                }],
                "status": "PERMISSION_DENIED",
            }}),
        ),
        Misbehave::TooManyRequests { retry_after_secs } => wire::json_with(
            429,
            &[("retry-after", retry_after_secs.to_string())],
            &json!({ "error": "rate_limited" }),
        ),
        Misbehave::InsufficientScope(scopes) => wire::json_with(
            403,
            &[(
                "www-authenticate",
                with_metadata(format!(
                    r#"Bearer error="insufficient_scope", scope="{}""#,
                    scopes.join(" ")
                )),
            )],
            &json!({ "error": "insufficient_scope" }),
        ),
        Misbehave::Unauthorized | Misbehave::UnauthorizedOn(_) => wire::json_with(
            401,
            &[(
                "www-authenticate",
                with_metadata(r#"Bearer error="invalid_token""#.to_owned()),
            )],
            &json!({ "error": "invalid_token" }),
        ),
    }
}
