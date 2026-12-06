//! Disconnecting: the connection deleted and its grant revoked at the vendor.

use connect_registry::{App, Revocation, Revokes};
use uuid::Uuid;

use connect_core::domain::{Error, ports::SLACK_HOME_BUDGET};

use super::{
    OAuthService,
    grants::{API_ISSUER, API_KEY_ISSUER, base_app_id},
    models::{DeletedGrant, Disconnected, RevokeError},
    slack::SLACK_APP_ID,
};

impl OAuthService {
    /// Deletes a user's connection, then revokes at the vendor unless another
    /// of the user's live connections needs the same grant. The delete commits
    /// first: a vendor that fails or hangs can't keep a connection alive.
    #[tracing::instrument(name = "connect.connections.delete", skip_all, fields(customer_id = %customer_id, app_id = %connect_core::domain::models::log_app_id(app_id), external_user_hash = %connect_core::domain::models::hash_user(user_id), outcome), err)]
    pub async fn disconnect(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<Disconnected>, Error> {
        // The bot's row goes with the connection's, and the bot is never used
        // once it's gone, so the Home is told first. A bot that can't be read
        // only costs the user's App Home its update.
        let bot = match &self.slack_home {
            Some(_) if app_id == SLACK_APP_ID => self
                .slack_bot(customer_id, user_id)
                .await
                .unwrap_or_else(|error| {
                    tracing::warn!(error = ?error, "Slack bot unreadable at disconnect");
                    None
                }),
            _ => None,
        };
        if let (Some(home), Some(bot)) = (&self.slack_home, &bot)
            && tokio::time::timeout(SLACK_HOME_BUDGET, home.disconnecting(customer_id, bot))
                .await
                .is_err()
        {
            tracing::warn!("Slack Home publish at disconnect timed out");
        }
        drop(bot);
        let app = self
            .apps
            .iter()
            .find(|app| app.id.as_str() == base_app_id(app_id));
        let group = app.map(|app| self.grant_group(app)).unwrap_or_default();
        let Some(deleted) = self
            .repository
            .delete_connection(customer_id, user_id, app_id, &group)
            .await?
        else {
            tracing::Span::current().record("outcome", "not_found");
            return Ok(None);
        };
        let mut vendor_grant_revoked = false;
        for grant in &deleted {
            // A key the user made at the vendor: no OAuth server issued it,
            // and sending it to one's revocation endpoint would only leak it.
            // The user deletes it at the vendor.
            if grant.issuer.as_deref() == Some(API_KEY_ISSUER) {
                continue;
            }
            // A second grant from the app's `[api]` flow is the API's own
            // OAuth server's, which may revoke elsewhere.
            let api_grant = grant.issuer.as_deref() == Some(API_ISSUER);
            let whole_grant =
                app.and_then(|app| app.revokes_for(api_grant)) == Some(Revokes::Grant);
            let kept_for = if grant.client_shared {
                Some("the same user's other app on this client")
            } else if whole_grant && grant.account_shared {
                Some("another live connection of the same vendor user")
            } else if whole_grant && self.whole_grants_shared_with.is_some() {
                Some("the other deployment, which shares this vendor app")
            } else {
                None
            };
            if let Some(kept_for) = kept_for {
                tracing::info!(
                    connection_id = %grant.connection_id,
                    app_id,
                    kept_for,
                    shared_with = self.whole_grants_shared_with.as_deref(),
                    "vendor grant left in place at disconnect"
                );
                continue;
            }
            let Some((app, (style, revocation_url))) =
                app.and_then(|app| Some((app, app.revocation_for(api_grant)?)))
            else {
                continue;
            };
            match self
                .revoke(customer_id, app, style, revocation_url, grant)
                .await
            {
                Ok(()) => vendor_grant_revoked = true,
                Err(error) => tracing::warn!(
                    connection_id = %grant.connection_id,
                    error = %error,
                    "vendor grant revocation failed"
                ),
            }
        }
        tracing::Span::current().record(
            "outcome",
            if vendor_grant_revoked {
                "revoked"
            } else {
                "deleted"
            },
        );
        Ok(Some(Disconnected {
            vendor_grant_revoked,
        }))
    }

    /// The apps whose grants a revoke of `app`'s may kill: every app revoking
    /// at one of the endpoints where `app`'s grants revoke the vendor user's
    /// whole grant. Google's revoke takes the whole project, so all of
    /// Google's apps are one group; empty when `app` only revokes tokens.
    fn grant_group(&self, app: &App) -> Vec<String> {
        let endpoints = |app: &App| -> Vec<(String, Revokes)> {
            [false, true]
                .into_iter()
                .filter_map(|api_grant| {
                    let (_, url) = app.revocation_for(api_grant)?;
                    Some((url.to_owned(), app.revokes_for(api_grant)?))
                })
                .collect()
        };
        let whole: Vec<String> = endpoints(app)
            .into_iter()
            .filter(|(_, revokes)| *revokes == Revokes::Grant)
            .map(|(url, _)| url)
            .collect();
        if whole.is_empty() {
            return Vec::new();
        }
        self.apps
            .iter()
            .filter(|other| endpoints(other).iter().any(|(url, _)| whole.contains(url)))
            .map(|other| other.id.as_str().to_owned())
            .collect()
    }

    #[tracing::instrument(name = "connect.grant.revoke", skip_all, fields(app_id = %app.id, connection_id = %deleted.connection_id, style = ?style, outcome))]
    async fn revoke(
        &self,
        customer_id: Uuid,
        app: &App,
        style: Revocation,
        revocation_url: &str,
        deleted: &DeletedGrant,
    ) -> Result<(), RevokeError> {
        let result = self
            .revoke_grant(customer_id, app, style, revocation_url, deleted)
            .await;
        // Recorded once, here.
        tracing::Span::current().record(
            "outcome",
            result
                .as_ref()
                .map_or_else(RevokeError::outcome, |()| "revoked"),
        );
        result
    }

    async fn revoke_grant(
        &self,
        customer_id: Uuid,
        app: &App,
        style: Revocation,
        revocation_url: &str,
        deleted: &DeletedGrant,
    ) -> Result<(), RevokeError> {
        let grant = self
            .cipher
            .open(customer_id, deleted.connection_id, &deleted.envelope)
            .await
            .map_err(|_| RevokeError::Cipher)?;
        let client = match style {
            Revocation::Rfc7009 | Revocation::Github | Revocation::JsonBasic => {
                self.revoke_client(customer_id, app, deleted).await
            }
            _ => None,
        };
        self.provider
            .revoke(style, revocation_url, &grant, client.as_ref())
            .await
    }
}
