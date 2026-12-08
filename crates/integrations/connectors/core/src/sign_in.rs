//! Finishing a sign-in to a server by URL, when its authorization server
//! redirects the browser back to Macro.
use crate::models::{ConnectorKey, Result, ServerUrl};
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;

/// A finished sign-in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedIn {
    user: MacroUserIdStr<'static>,
    keys: Vec<ConnectorKey>,
}

impl SignedIn {
    /// The user who signed in.
    pub fn user(&self) -> &MacroUserIdStr<'static> {
        &self.user
    }

    /// The server they connected.
    pub fn keys(&self) -> &[ConnectorKey] {
        &self.keys
    }
}

/// The OAuth client that signs users in to servers by URL.
///
/// Object-safe (`#[async_trait]`) so [`ServerSignIns`] names no adapter type.
#[async_trait::async_trait]
pub trait ServerAuthorization: Send + Sync {
    /// Exchange the code the authorization server redirected back with, and
    /// store the grant. Answers whose sign-in it was and the server's address.
    async fn complete(
        &self,
        code: &str,
        state: &str,
    ) -> Result<(MacroUserIdStr<'static>, ServerUrl), rootcause::Report>;

    /// Macro's public OAuth client metadata document, which authorization
    /// servers fetch by the client id URL.
    fn client_metadata(&self) -> serde_json::Value;
}

/// Signing in to servers by URL from a vendor's redirect.
pub trait ServerSignInService: Send + Sync + 'static {
    /// Finish the sign-in the redirect carries.
    fn complete_sign_in(
        &self,
        code: &str,
        state: &str,
    ) -> impl Future<Output = Result<SignedIn>> + Send;

    /// Macro's public OAuth client metadata document.
    fn client_metadata(&self) -> serde_json::Value;
}

/// [`ServerSignInService`] over the OAuth client.
#[derive(Clone)]
pub struct ServerSignIns {
    authorization: Arc<dyn ServerAuthorization>,
}

impl ServerSignIns {
    /// Sign-ins through `authorization`.
    pub fn new(authorization: Arc<dyn ServerAuthorization>) -> Self {
        Self { authorization }
    }
}

impl ServerSignInService for ServerSignIns {
    #[tracing::instrument(name = "connectors.complete_sign_in", skip_all, err, fields(connectors = tracing::field::Empty))]
    async fn complete_sign_in(&self, code: &str, state: &str) -> Result<SignedIn> {
        let (user, url) = self.authorization.complete(code, state).await?;
        let keys = vec![ConnectorKey::Server(url)];
        tracing::Span::current().record("connectors", keys.len());

        Ok(SignedIn { user, keys })
    }

    fn client_metadata(&self) -> serde_json::Value {
        self.authorization.client_metadata()
    }
}
