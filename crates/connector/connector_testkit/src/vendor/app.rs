//! A GitHub-App-style vendor: the install page, the installing user's
//! sign-in and installation list (the ownership check), and installation
//! tokens minted for an RS256 JWT signed with the app's private key.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bytes::Bytes;
use http::Response;
use rsa::pkcs1::{DecodeRsaPrivateKey, EncodeRsaPrivateKey, LineEnding};
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::signature::Verifier;
use rsa::{RsaPrivateKey, RsaPublicKey};
use serde_json::{Value, json};
use sha2::Sha256;
use url::Url;

use super::oauth::{Rules, error, form_body, presented};
use super::profile::APP_ID;
use super::state::{Code, GrantKind, State};
use super::template::Vars;
use super::{Consent, Refusal, Seen, wire};

/// The app's private key: a fixed 1024-bit test key (PKCS#1 DER), so tests
/// sign quickly in debug builds and never generate keys.
const APP_KEY_DER: &[u8] = include_bytes!("../../fixtures/keys/github_app.der");
/// A key the vendor doesn't trust, for tests that sign with the wrong one.
#[cfg(test)]
pub(super) const UNTRUSTED_KEY_DER: &[u8] = include_bytes!("../../fixtures/keys/untrusted.der");

/// GitHub allows a JWT to live at most ten minutes, and its `iat` a minute of skew.
const MAX_JWT_LIFE: u64 = 600;
const SKEW: u64 = 60;
/// Installation tokens live an hour unless the profile says otherwise.
const INSTALLATION_TTL: u64 = 3600;

fn app_key() -> RsaPrivateKey {
    RsaPrivateKey::from_pkcs1_der(APP_KEY_DER).expect("the fixture app key is PKCS#1 DER")
}

/// The app's private key as PEM (PKCS#1, what GitHub hands out).
pub(super) fn app_key_pem() -> String {
    app_key()
        .to_pkcs1_pem(LineEnding::LF)
        .expect("the fixture app key encodes")
        .to_string()
}

pub(super) fn app_public_key() -> RsaPublicKey {
    app_key().to_public_key()
}

/// Why GitHub would refuse this JWT, if it would.
pub(super) fn verify_jwt(
    key: &RsaPublicKey,
    jwt: &str,
    app_id: &str,
    now: u64,
) -> Result<(), &'static str> {
    let mut parts = jwt.split('.');
    let (Some(head), Some(claims), Some(sig), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err("A JSON web token could not be decoded");
    };
    let decode = |s: &str| URL_SAFE_NO_PAD.decode(s).ok();
    let json = |s: &str| decode(s).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let header = json(head).ok_or("A JSON web token could not be decoded")?;
    if header.get("alg").and_then(Value::as_str) != Some("RS256") {
        return Err("the JWT must be signed with RS256");
    }
    let sig = decode(sig)
        .and_then(|b| Signature::try_from(b.as_slice()).ok())
        .ok_or("A JSON web token could not be decoded")?;
    VerifyingKey::<Sha256>::new(key.clone())
        .verify(format!("{head}.{claims}").as_bytes(), &sig)
        .map_err(|_| "the JWT's signature doesn't verify with the app's key")?;
    let claims = json(claims).ok_or("A JSON web token could not be decoded")?;
    let iss = match claims.get("iss") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    if iss != app_id {
        return Err("'Issuer' claim ('iss') must be the app's ID");
    }
    let (Some(iat), Some(exp)) = (
        claims.get("iat").and_then(Value::as_u64),
        claims.get("exp").and_then(Value::as_u64),
    ) else {
        return Err("the JWT needs integer 'iat' and 'exp' claims");
    };
    if iat > now + SKEW {
        return Err("'Issued at' claim ('iat') must be an Integer representing a time in the past");
    }
    if exp <= now {
        return Err("'Expiration time' claim ('exp') must be in the future");
    }
    if exp > now + MAX_JWT_LIFE || exp <= iat || exp - iat > MAX_JWT_LIFE {
        return Err("'Expiration time' claim ('exp') is too far in the future");
    }
    Ok(())
}

impl State {
    /// The install page: installs the app on the account and sends the
    /// browser to the setup URL with `code`, `installation_id`,
    /// `setup_action=install` and `state`.
    pub(super) fn install_page(
        &mut self,
        v: usize,
        url: &Url,
        consent: &Consent,
    ) -> Result<Url, Refusal> {
        let q = wire::query(url).map_err(Refusal::BadRequest)?;
        let state = q
            .get("state")
            .filter(|s| !s.is_empty())
            .ok_or(Refusal::MissingState)?;
        let mut back = Url::parse(&self.vendors[v].redirect_uri)
            .map_err(|e| Refusal::BadRequest(e.to_string()))?;
        let Some(account) = consent.account() else {
            back.query_pairs_mut()
                .append_pair("error", "access_denied")
                .append_pair("state", state);
            return Ok(back);
        };
        let a = self
            .account_named(v, account)
            .ok_or(Refusal::UnknownAccount)?;
        for g in self
            .grants
            .iter_mut()
            .filter(|g| g.vendor == v && g.account == a && g.kind == GrantKind::Installation)
        {
            g.live = false;
        }
        self.vendors[v].accounts[a].installed = true;
        self.new_grant(v, a, GrantKind::Installation, None, Vec::new(), None);
        let code = Code {
            vendor: v,
            account: a,
            client: self.vendors[v].clients[0].id.clone(),
            redirect_uri: None,
            challenge: None,
            scopes: Vec::new(),
            resource: None,
            expires_at: self.code_expiry(),
            used: false,
            grant: None,
            kind: GrantKind::AppUser,
        };
        let code = self.issue_code(code);
        self.vendors[v].stats.authorizations += 1;
        let installation = self.vendors[v].accounts[a]
            .config
            .get("installation_id")
            .cloned()
            .unwrap_or_default();
        back.query_pairs_mut()
            .append_pair("code", &code)
            .append_pair("installation_id", &installation)
            .append_pair("setup_action", "install")
            .append_pair("state", state);
        Ok(back)
    }

    /// The installing user's sign-in: the install's `code` for a user token,
    /// with the app's OAuth client authenticating in the profile's style.
    pub(super) fn user_token_endpoint(
        &mut self,
        v: usize,
        seen: &Seen,
        rules: &Rules,
    ) -> Response<Bytes> {
        let res = (|| {
            let form = form_body(seen)?;
            let client = self.authenticate(v, &presented(seen, &form)?)?;
            if form
                .get("grant_type")
                .is_some_and(|g| g != "authorization_code")
            {
                return Err(error(
                    400,
                    "unsupported_grant_type",
                    "unsupported grant_type",
                ));
            }
            let value = form
                .get("code")
                .ok_or_else(|| error(400, "invalid_request", "no code"))?;
            let code = self
                .codes
                .get(value)
                .filter(|c| c.vendor == v && c.kind == GrantKind::AppUser)
                .cloned()
                .ok_or_else(|| error(400, "invalid_grant", "unknown code"))?;
            if code.used {
                return Err(error(400, "invalid_grant", "the code was already used"));
            }
            if let Some(c) = self.codes.get_mut(value) {
                c.used = true;
            }
            if code.expires_at <= self.now() || code.client != client.id {
                return Err(error(
                    400,
                    "invalid_grant",
                    "the code expired or isn't this client's",
                ));
            }
            if form
                .get("redirect_uri")
                .is_some_and(|r| *r != self.vendors[v].redirect_uri)
            {
                return Err(error(400, "invalid_grant", "redirect_uri isn't the app's"));
            }
            let g = self.new_grant(
                v,
                code.account,
                GrantKind::AppUser,
                Some(client.id),
                Vec::new(),
                None,
            );
            let token = self.issue_access(g, None);
            self.vendors[v].stats.code_exchanges += 1;
            Ok(wire::json(
                200,
                &json!({ "access_token": token, "token_type": "bearer", "scope": "" }),
            ))
        })();
        res.unwrap_or_else(|e| e.answer(rules.slack))
    }

    /// `GET /user/installations` with the installing user's token.
    pub(super) fn installations(&mut self, v: usize, seen: &Seen) -> Response<Bytes> {
        if seen.method != http::Method::GET {
            return wire::json(405, &json!({ "message": "Method not allowed" }));
        }
        let g = match self.token_grant(v, wire::bearer(seen), &[GrantKind::AppUser]) {
            Ok(g) => g,
            Err(_) => {
                self.vendors[v].stats.refused_calls += 1;
                return wire::json(401, &json!({ "message": "Bad credentials" }));
            }
        };
        self.vendors[v].stats.api_calls += 1;
        let acct = &self.vendors[v].accounts[self.grants[g].account];
        let installations: Vec<Value> = if acct.installed {
            let id = acct
                .config
                .get("installation_id")
                .cloned()
                .unwrap_or_default();
            let id = id.parse::<u64>().map_or(json!(id), |n| json!(n));
            vec![json!({
                "id": id,
                "app_id": APP_ID.parse::<u64>().unwrap_or_default(),
                "account": { "login": acct.spec.label, "id": acct.spec.id },
            })]
        } else {
            Vec::new()
        };
        wire::json(
            200,
            &json!({ "total_count": installations.len(), "installations": installations }),
        )
    }

    /// `POST /app/installations/{id}/access_tokens` with the app's JWT.
    pub(super) fn mint_installation_token(
        &mut self,
        v: usize,
        seen: &Seen,
        vars: &Vars,
    ) -> Response<Bytes> {
        let refuse = |s: &mut State, status: u16, message: &str| {
            s.vendors[v].stats.refused_refreshes += 1;
            wire::json(status, &json!({ "message": message }))
        };
        let now = self.now();
        let Some(key) = self.vendors[v].app_key.clone() else {
            return refuse(self, 500, "the vendor has no app key");
        };
        let Some(jwt) = wire::bearer(seen) else {
            return refuse(self, 401, "A JSON web token could not be decoded");
        };
        if let Err(message) = verify_jwt(&key, jwt, APP_ID, now) {
            return refuse(self, 401, message);
        }
        let Some(a) = self.account_for(v, vars) else {
            return refuse(self, 404, "Not Found");
        };
        let grant = self.grants.iter().position(|g| {
            g.vendor == v && g.account == a && g.live && g.kind == GrantKind::Installation
        });
        let Some(g) = grant.filter(|_| self.vendors[v].accounts[a].installed) else {
            return refuse(self, 404, "Not Found");
        };
        if self.grants[g].issued > 0 {
            self.vendors[v].stats.refreshes += 1;
        }
        let ttl = self.vendors[v].profile.ttl.unwrap_or(INSTALLATION_TTL);
        let token = self.issue_access(g, Some(ttl));
        wire::json(
            201,
            &json!({
                "token": token,
                "expires_at": wire::rfc3339(now + ttl),
                "permissions": { "contents": "read", "metadata": "read" },
                "repository_selection": "all",
            }),
        )
    }
}
