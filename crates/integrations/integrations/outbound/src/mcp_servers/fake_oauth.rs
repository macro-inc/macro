//! An [`OAuthClient`] for the sources' tests: it records each sign-in it is
//! asked to start, holds sign-ins pending by state, and redeems a pending
//! one with a fresh grant for its server.

use crate::mcp_servers::models::{MacroUserIdStr, McpServerRecord, StoredCredentials};
use crate::mcp_servers::store::{OAuthClient, PendingSignIn};
use oauth2::basic::BasicTokenType;
use oauth2::{AccessToken, StandardTokenResponse};
use rmcp::transport::auth::VendorExtraTokenFields;
use std::sync::Mutex;

/// The authorization URL every started sign-in answers.
pub const AUTHORIZE: &str = "https://auth.example.com/authorize?state=abc";

/// Sign-ins started, pending and redeemed, in memory.
#[derive(Default)]
pub struct FakeOAuth {
    /// Each sign-in started: the server address and name it was started with.
    pub started: Mutex<Vec<(String, String)>>,
    /// State → the sign-in pending under it.
    pub pending: Mutex<Vec<(String, PendingSignIn)>>,
    /// The states redeemed.
    pub redeemed: Mutex<Vec<String>>,
}

impl FakeOAuth {
    /// A client with one sign-in pending under `state`, for `user` to the
    /// server at `server_url`.
    pub fn pending_for(state: &str, user: MacroUserIdStr<'static>, server_url: &str) -> Self {
        Self {
            pending: Mutex::new(vec![(
                state.to_owned(),
                PendingSignIn {
                    user,
                    server_url: server_url.to_owned(),
                },
            )]),
            ..Self::default()
        }
    }
}

/// A finished grant with a token of unknown expiry, which is handed out
/// without a refresh.
pub fn granted(token: &str) -> StoredCredentials {
    StoredCredentials::new(
        "client".to_owned(),
        Some(StandardTokenResponse::new(
            AccessToken::new(token.to_owned()),
            BasicTokenType::Bearer,
            VendorExtraTokenFields::default(),
        )),
        Vec::new(),
        None,
    )
}

impl OAuthClient for FakeOAuth {
    async fn start_authorization(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        server_url: &str,
        server_name: &str,
    ) -> anyhow::Result<String> {
        self.started
            .lock()
            .unwrap()
            .push((server_url.to_owned(), server_name.to_owned()));
        Ok(AUTHORIZE.to_owned())
    }

    async fn pending_sign_in(&self, state: &str) -> anyhow::Result<Option<PendingSignIn>> {
        Ok(self
            .pending
            .lock()
            .unwrap()
            .iter()
            .find(|(pending, _)| pending == state)
            .map(|(_, sign_in)| sign_in.clone()))
    }

    async fn exchange_authorization_code(
        &self,
        _code: &str,
        state: &str,
    ) -> anyhow::Result<McpServerRecord> {
        let mut pending = self.pending.lock().unwrap();
        let index = pending
            .iter()
            .position(|(pending, _)| pending == state)
            .ok_or_else(|| anyhow::anyhow!("no pending authorization for state"))?;
        let (_, sign_in) = pending.remove(index);
        self.redeemed.lock().unwrap().push(state.to_owned());
        Ok(McpServerRecord {
            icon_url: None,
            user_id: sign_in.user,
            url: sign_in.server_url,
            server_name: "Signed in".to_owned(),
            credentials: Some(granted("fresh")),
            static_auth: None,
            enabled: true,
        })
    }
}
