//! Grants made the way the old service made them, then moved into this
//! service's store as the migration job would: the only way to hold a grant
//! issued to a client that is retired now.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use bytes::Bytes;
use connector_core::model::{
    Account, AccountId, ClientAuth, Connection, ConnectionConfig, ConnectionId, Credential,
    MacroUserId, OAuthClient, Scope, Secret, Status, StoredConnection,
};
use connector_core::ports::outbound::{Clock, ConnectionRepo, Transport, Vault};
use connector_core::provider_def::ConnectDef;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::World;
use super::flow::query;
use crate::modes::Mode;
use crate::vendor::Consent;

/// The PKCE verifier legacy grants use (RFC 7636 appendix B's).
const LEGACY_VERIFIER: &str = "dBjftJeZ4CK-dBjftJeZ4CK-dBjftJeZ4CK-dBjftJeZ4CK";
/// The `state` legacy grants use.
const LEGACY_STATE: &str = "legacy-state";

impl World {
    /// Runs an OAuth code grant for vendor account `account` of `mode`
    /// directly against the vendor with `client` (any of the installed
    /// clients, current or retired), as the old service did; seals the
    /// tokens and stores the row for `user` with `client` as the issuing
    /// client, as the migration job does. Returns the stored connection.
    /// Only for `oauth2_code` definitions without fields asked first.
    pub async fn legacy_grant(
        &self,
        user: &MacroUserId,
        mode: &Mode,
        account: &str,
        client: &OAuthClient,
    ) -> Connection {
        let def = mode
            .resolved
            .as_ref()
            .unwrap_or_else(|| panic!("mode {} has no definition", mode.name));
        let Some(ConnectDef::Oauth2Code {
            authorize_url,
            token_url,
            scopes,
            pkce,
            params,
            ask_first,
            token_path,
            ..
        }) = &def.connect
        else {
            panic!("legacy grants are OAuth code grants; {} isn't", def.id.0)
        };
        assert!(ask_first.is_empty(), "{}: fields asked first", def.id.0);

        // Consent, as the old service sent the browser.
        let mut authorize = super::parse(authorize_url);
        {
            let mut q = authorize.query_pairs_mut();
            q.append_pair("response_type", "code")
                .append_pair("client_id", &client.id.0)
                .append_pair("redirect_uri", self.callback.as_str())
                .append_pair("state", LEGACY_STATE);
            if !scopes.is_empty() {
                let joined: Vec<&str> = scopes.iter().map(|s| s.0.as_str()).collect();
                q.append_pair("scope", &joined.join(" "));
            }
            if *pkce {
                let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(LEGACY_VERIFIER));
                q.append_pair("code_challenge", &challenge)
                    .append_pair("code_challenge_method", "S256");
            }
            for (k, v) in params {
                q.append_pair(k, v);
            }
        }
        let back = self
            .vendor
            .browse(
                &authorize,
                &Consent::Approve {
                    account: account.to_owned(),
                },
            )
            .unwrap_or_else(|r| panic!("{}: the vendor refused a legacy consent: {r:?}", def.id.0));
        let back = query(&back);
        assert_eq!(back.get("state").map(String::as_str), Some(LEGACY_STATE));
        let code = back
            .get("code")
            .unwrap_or_else(|| panic!("{}: no code on the callback: {back:?}", def.id.0));

        // The code exchange, with the client's own authentication.
        let mut form = url::form_urlencoded::Serializer::new(String::new());
        form.append_pair("grant_type", "authorization_code")
            .append_pair("code", code)
            .append_pair("redirect_uri", self.callback.as_str());
        if *pkce {
            form.append_pair("code_verifier", LEGACY_VERIFIER);
        }
        let mut req = http::Request::post(token_url.as_str())
            .header(
                http::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .header(http::header::ACCEPT, "application/json");
        let secret = client.secret.as_ref().map(|s| s.0.as_str()).unwrap_or("");
        match client.auth {
            ClientAuth::Basic => {
                let basic = STANDARD.encode(format!("{}:{secret}", client.id.0));
                req = req.header(http::header::AUTHORIZATION, format!("Basic {basic}"));
            }
            ClientAuth::Post => {
                form.append_pair("client_id", &client.id.0)
                    .append_pair("client_secret", secret);
            }
            ClientAuth::None => {
                form.append_pair("client_id", &client.id.0);
            }
        }
        let req = req
            .body(Bytes::from(form.finish()))
            .unwrap_or_else(|e| panic!("bad token request: {e}"));
        let res = Transport::send(&self.vendor, req)
            .await
            .unwrap_or_else(|e| panic!("{}: legacy code exchange failed: {e:?}", def.id.0));
        assert!(
            res.status().is_success(),
            "{}: legacy code exchange answered {}",
            def.id.0,
            res.status()
        );
        let json: Value = serde_json::from_slice(res.body())
            .unwrap_or_else(|e| panic!("{}: token response is not JSON: {e}", def.id.0));
        let holder = match token_path.as_deref().and_then(|p| p.rsplit_once('.')) {
            Some((parent, _)) => parent
                .split('.')
                .fold(&json, |v, key| v.get(key).unwrap_or(&Value::Null)),
            None => &json,
        };
        let text = |key: &str| holder.get(key).and_then(Value::as_str).map(str::to_owned);
        let access = text("access_token")
            .unwrap_or_else(|| panic!("{}: no access token in {json}", def.id.0));
        let now = Clock::now(self.clock.as_ref());
        let expires_at = holder
            .get("expires_in")
            .and_then(Value::as_u64)
            .map(|s| now + s);
        let granted = text("scope")
            .map(|s| {
                s.split([' ', ','])
                    .filter(|s| !s.is_empty())
                    .map(|s| Scope(s.to_owned()))
                    .collect()
            })
            .unwrap_or_else(|| scopes.clone());
        let credential = Credential::Token {
            access: Secret(access),
            refresh: text("refresh_token").map(Secret),
            expires_at,
        };

        // Moved in: sealed for this user and connection, issuing client kept.
        let id = ConnectionId(format!("conn_legacy_{account}_{}", client.id.0));
        let sealed = self
            .vault
            .seal(user, &id, &credential)
            .await
            .unwrap_or_else(|e| panic!("sealing a legacy grant failed: {e:?}"));
        let row = StoredConnection {
            connection: Connection {
                id,
                user: user.clone(),
                provider: def.id.clone(),
                account: Account {
                    id: AccountId(account.to_owned()),
                    label: account.to_owned(),
                },
                scopes: granted,
                status: Status::Active,
            },
            config: ConnectionConfig::default(),
            sealed,
            client: Some(client.id.clone()),
            expires_at,
            issued_at: None,
            version: 1,
        };
        self.connections
            .upsert(row)
            .await
            .unwrap_or_else(|e| panic!("storing a legacy grant failed: {e:?}"))
            .connection
    }
}
