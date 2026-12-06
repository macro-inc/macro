//! Stored grants: loading one for the gateway or token export, and what an
//! active connection serves.

use chrono::{Duration, Utc};
use connect_registry::{Access, ApiOAuth, App, Status};
use tracing::Instrument as _;
use uuid::Uuid;

use crate::domain::{ApiLeg, ConnectionStatus, REAUTH_VENDOR_REJECTED};
use connect_core::domain::{
    Error, Grant,
    ports::{Disconnects, Grants, SlackBot, SlackBots},
};

use super::{
    OAuthService,
    models::RefreshError,
    refresh::{REFRESH_WINDOW, RefreshFor, UNSETTLED_RETRY},
};

/// Marks states and connections that came from an app's `[api]` OAuth flow,
/// not from the MCP server's authorization server.
pub(super) const API_ISSUER: &str = "connect:api";

/// Marks connections that hold a key the user pasted, from an app's
/// `[api_key]`: never refreshed, and never revoked at the vendor, whose OAuth
/// server didn't issue it.
pub const API_KEY_ISSUER: &str = "connect:api_key";

/// A second grant lives in its own hidden connection row, so it takes the same
/// lock and refresh as any grant. Listings skip these rows; delete takes both.
pub(super) const API_ROW_SUFFIX: &str = ":api";

/// Scopes that only say who the user is: a grant from before an app asked for
/// one still does the job, so it needn't consent again. Google's `openid`,
/// added 2026-11-18 so a disconnect can tell its Google user.
const IDENTITY_SCOPES: &[&str] = &["openid"];

/// Whether an `[api]` grant that also serves the MCP is current: issued by the
/// API's OAuth, with every scope the app asks for now but the identity ones.
/// Token export answers needs_reauth for any other.
fn api_grant_is_current(api: &ApiOAuth, issuer: Option<&str>, scopes: &[String]) -> bool {
    issuer == Some(API_ISSUER)
        && api
            .scopes
            .iter()
            .filter(|scope| !IDENTITY_SCOPES.contains(&scope.as_str()))
            .all(|scope| api.covers(scopes, scope))
}

/// What an active connection serves: the MCP always, and the vendor's API
/// when token export would hand over a grant for it. It reads the stored
/// grants the way `export` does, so a connection without `Api` here is one
/// whose export answers needs_reauth (or, for an app with no API in the
/// catalog, one nobody should call the API with).
///
/// - No `api` in the app's `access`: MCP only.
/// - An `[api]` grant that serves the MCP too: current per
///   `api_grant_is_current`.
/// - A separate `[api]` grant or an `[api_key]` key (Granola): the hidden
///   `<app>:api` row exists and is active.
/// - Otherwise the MCP's own grant calls the API.
pub fn connection_access(app: &App, scopes: &[String], leg: &ApiLeg) -> Vec<Access> {
    let mut access = vec![Access::Mcp];
    if !app.access.contains(&Access::Api) {
        return access;
    }
    let serves_api = match (&app.api, &app.api_key) {
        (Some(api), _) if api.serves_mcp => {
            api_grant_is_current(api, leg.issuer.as_deref(), scopes)
        }
        (Some(_), _) | (None, Some(_)) => {
            matches!(leg.api_row, Some(ConnectionStatus::Active))
        }
        (None, None) => true,
    };
    if serves_api {
        access.push(Access::Api);
    }
    access
}

/// What a listed connection serves, by its app id: [`connection_access`] for
/// its app, or nothing for an app gone from the catalog.
pub fn connection_access_for(
    apps: &[App],
    app_id: &str,
    scopes: &[String],
    leg: &ApiLeg,
) -> Vec<Access> {
    apps.iter()
        .find(|app| app.id.as_str() == app_id)
        .map(|app| connection_access(app, scopes, leg))
        .unwrap_or_default()
}

pub(super) fn base_app_id(app_id: &str) -> &str {
    app_id.strip_suffix(API_ROW_SUFFIX).unwrap_or(app_id)
}

/// The vendor user in a workers-oauth-provider access token,
/// `userId:grantId:secret`; `None` for any other shape.
pub fn token_user(access_token: &str) -> Option<&str> {
    let mut parts = access_token.split(':');
    let (Some(user), Some(grant), Some(secret), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    (!user.is_empty() && !grant.is_empty() && !secret.is_empty()).then_some(user)
}

/// What Connect keeps of a vendor's user id: its SHA-256, hex. Only ever
/// compared, so the id itself never reaches the database.
pub fn account_digest(account: &str) -> String {
    use sha2::{Digest as _, Sha256};
    Sha256::digest(account.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What a grant read ended in, for its span's `outcome`: `ok` on success,
/// `vendor_failed` for a vendor that failed (502 `oauth_failed`), told apart
/// from a fault of Connect's.
pub(super) fn grant_outcome<T>(result: &Result<T, Error>, ok: &'static str) -> &'static str {
    match result {
        Ok(_) => ok,
        Err(Error::NotFound) => "not_found",
        Err(Error::NeedsReauth) => "needs_reauth",
        Err(Error::OAuth) => "vendor_failed",
        Err(_) => "error",
    }
}

impl OAuthService {
    /// The grant the vendor's MCP server takes.
    pub async fn mcp_grant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Grant, Error> {
        self.load_grant(customer_id, user_id, app_id, None).await
    }

    /// The grant for calling the vendor directly: the API one, for an app that has one.
    #[tracing::instrument(name = "connect.connections.export", skip_all, fields(customer_id = %customer_id, app_id = %connect_core::domain::models::log_app_id(app_id), outcome), err)]
    pub async fn export(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Grant, Error> {
        let result = self.export_inner(customer_id, user_id, app_id).await;
        // Recorded once, here. A vendor that failed is told apart from a
        // fault of Connect's: both answer 502 `oauth_failed`.
        tracing::Span::current().record("outcome", grant_outcome(&result, "exported"));
        result
    }

    async fn export_inner(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Grant, Error> {
        let app = self.app(app_id)?;
        if app.api.is_none() && app.api_key.is_none() {
            return self.load_grant(customer_id, user_id, app_id, None).await;
        }
        // Grants from before the app had API access, or without every scope
        // it asks for now (an older grant, a box unticked at consent), don't
        // do the job: send those users through connect again, instead of a
        // vendor 401 or an obscure 403.
        if let Some(api) = app.api.as_ref().filter(|api| api.serves_mcp) {
            let locked = self
                .repository
                .lock_grant(customer_id, user_id, app_id)
                .await?
                .ok_or(Error::NotFound)?;
            let record = locked.record();
            let current = api_grant_is_current(api, record.issuer.as_deref(), &record.scopes);
            locked.commit().await?;
            if !current {
                self.mark_needs_reauth(customer_id, user_id, app_id).await?;
                return Err(Error::NeedsReauth);
            }
            return self.load_grant(customer_id, user_id, app_id, None).await;
        }
        // The API's grant, or the user's key for an `[api_key]` app: that one
        // has no expiry, so it's returned as stored and never refreshed.
        let row = format!("{app_id}{API_ROW_SUFFIX}");
        match self.load_grant(customer_id, user_id, &row, None).await {
            // The API leg needs a new consent; the MCP grant beside it stays
            // usable, and without one there's nothing to reconnect.
            Err(Error::NotFound | Error::NeedsReauth) => {
                let connected = self
                    .repository
                    .lock_grant(customer_id, user_id, app_id)
                    .await?
                    .ok_or(Error::NotFound)?;
                connected.commit().await?;
                Err(Error::NeedsReauth)
            }
            result => result,
        }
    }

    /// Where the gateway forwards this user's MCP requests.
    pub async fn mcp_url(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<String, Error> {
        let app = self
            .apps
            .iter()
            .find(|app| app.id.as_str() == app_id && app.status == Status::Live)
            .ok_or(Error::NotFound)?;
        match self.server_url(app, customer_id, user_id, None).await {
            Err(Error::InvalidRequest(_)) => Err(Error::NotFound),
            result => result,
        }
    }

    /// After the vendor refused a token: the refreshed grant to retry with
    /// (when `can_retry`), `None` when the caller can't retry, or an error.
    /// A refusal of a token just refreshed (`already_retried`) is the
    /// vendor's failure while the grant has a refresh token, and needs a new
    /// consent without one.
    #[tracing::instrument(name = "connect.grant.recover", skip_all, fields(customer_id = %customer_id, app_id = %connect_core::domain::models::log_app_id(app_id), already_retried = already_retried, can_retry = can_retry, outcome))]
    pub async fn recover_vendor_unauthorized(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: &str,
        can_retry: bool,
        already_retried: bool,
    ) -> Result<Option<Grant>, Error> {
        let result = self
            .recover_vendor_unauthorized_inner(
                customer_id,
                user_id,
                app_id,
                rejected_access_token,
                can_retry,
                already_retried,
            )
            .await;
        // Recorded once, here.
        tracing::Span::current().record(
            "outcome",
            match &result {
                Ok(Some(_)) => "reloaded",
                Ok(None) => "none",
                Err(Error::NeedsReauth) => "needs_reauth",
                Err(Error::OAuth) => "vendor_failed",
                Err(_) => "error",
            },
        );
        result
    }

    async fn recover_vendor_unauthorized_inner(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: &str,
        can_retry: bool,
        already_retried: bool,
    ) -> Result<Option<Grant>, Error> {
        if already_retried {
            // The vendor refused a token it just issued. With a refresh token
            // the grant is alive (the refresh worked), so this is the vendor's
            // failure, not the user's; without one, reconnecting is the only
            // way back.
            let mut locked = self
                .repository
                .lock_grant(customer_id, user_id, app_id)
                .await?
                .ok_or(Error::NotFound)?;
            let grant = self
                .cipher
                .open(
                    customer_id,
                    locked.record().stored.connection_id,
                    &locked.record().stored.envelope,
                )
                .await?;
            if grant.refresh_token.is_some() {
                locked.commit().await?;
                return Err(Error::OAuth);
            }
            locked.needs_reauth(Some(REAUTH_VENDOR_REJECTED)).await?;
            locked.commit().await?;
            return Err(Error::NeedsReauth);
        }
        if can_retry {
            return self
                .load_grant(customer_id, user_id, app_id, Some(rejected_access_token))
                .await
                .map(Some);
        }
        Ok(None)
    }

    async fn mark_needs_reauth(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<(), Error> {
        let mut locked = self
            .repository
            .lock_grant(customer_id, user_id, app_id)
            .await?
            .ok_or(Error::NotFound)?;
        locked.needs_reauth(None).await?;
        locked.commit().await
    }

    async fn load_grant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: Option<&str>,
    ) -> Result<Grant, Error> {
        self.load_grant_for(
            customer_id,
            user_id,
            app_id,
            rejected_access_token,
            RefreshFor::Request,
        )
        .await
    }

    pub(super) async fn load_grant_for(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: Option<&str>,
        refresh_for: RefreshFor,
    ) -> Result<Grant, Error> {
        let service = self.clone();
        let user_id = user_id.to_owned();
        let app_id = app_id.to_owned();
        let rejected_access_token = rejected_access_token.map(str::to_owned);
        // Its own task: if the caller hangs up mid-refresh, a vendor that
        // already rotated the refresh token still gets its new one saved.
        tokio::spawn(
            async move {
                service
                    .load_grant_locked(
                        customer_id,
                        &user_id,
                        &app_id,
                        rejected_access_token.as_deref(),
                        refresh_for,
                    )
                    .await
            }
            .in_current_span(),
        )
        .await
        .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
    }

    /// Loads a grant under its lock, refreshing it when it is due: every
    /// grant the gateway, token export and the keep-alive sweep use.
    #[tracing::instrument(name = "connect.grant.load", skip_all, fields(customer_id = %customer_id, app_id = %connect_core::domain::models::log_app_id(app_id), connection_id, outcome))]
    async fn load_grant_locked(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: Option<&str>,
        refresh_for: RefreshFor,
    ) -> Result<Grant, Error> {
        let mut outcome = "error";
        let result = self
            .load_grant_locked_inner(
                customer_id,
                user_id,
                app_id,
                rejected_access_token,
                refresh_for,
                &mut outcome,
            )
            .await;
        // Recorded once, here: tracing's log output appends every record of
        // a field, so a placeholder outcome would print beside the real one.
        tracing::Span::current().record("outcome", outcome);
        result
    }

    /// [`Self::load_grant_locked`], saying in `outcome` how it ended.
    async fn load_grant_locked_inner(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: Option<&str>,
        refresh_for: RefreshFor,
        outcome: &mut &'static str,
    ) -> Result<Grant, Error> {
        let Some(mut locked) = self
            .repository
            .lock_grant(customer_id, user_id, app_id)
            .await?
        else {
            *outcome = "not_found";
            return Err(Error::NotFound);
        };
        let record = locked.record();
        tracing::Span::current().record(
            "connection_id",
            tracing::field::display(record.stored.connection_id),
        );
        if record.needs_reauth {
            *outcome = "needs_reauth";
            return Err(Error::NeedsReauth);
        }
        let mut grant = self
            .cipher
            .open(
                customer_id,
                record.stored.connection_id,
                &record.stored.envelope,
            )
            .await?;
        if rejected_access_token.is_some_and(|token| token == grant.access_token)
            || grant
                .expires_at
                .is_some_and(|expiry| expiry <= Utc::now() + REFRESH_WINDOW)
            || grant.refresh_by.is_some_and(|by| by <= Utc::now())
        {
            grant = match self
                .refresh_grant(
                    &mut *locked,
                    customer_id,
                    user_id,
                    app_id,
                    &grant,
                    refresh_for,
                )
                .await
            {
                Ok(refreshed) => refreshed,
                Err(RefreshError::InvalidGrant) => {
                    locked.needs_reauth(Some(REAUTH_VENDOR_REJECTED)).await?;
                    locked.commit().await?;
                    *outcome = "needs_reauth";
                    return Err(Error::NeedsReauth);
                }
                // The vendor failed, so the grant is unsettled: a refresh
                // it never answered may have rotated the refresh token, and
                // only a new try inside the vendor's reuse interval gets the
                // rotated one. The sweep makes that try, used or not.
                Err(RefreshError::Unavailable { retry_after }) => {
                    let wait = retry_after
                        .and_then(|wait| Duration::from_std(wait).ok())
                        .map_or(UNSETTLED_RETRY, |wait| wait.max(UNSETTLED_RETRY));
                    locked.retry_by(Utc::now() + wait).await?;
                    locked.commit().await?;
                    *outcome = "vendor_unavailable";
                    return Err(Error::OAuth);
                }
                Err(RefreshError::Other(error)) => return Err(error),
            };
            locked.commit().await?;
            *outcome = "refreshed";
        } else {
            locked.commit().await?;
            *outcome = "cached";
        }
        Ok(grant)
    }
}

// The OAuth service as the other contexts see it: the ports in
// `connect_core::domain::ports`, each a plain delegation to its own method.

#[async_trait::async_trait]
impl Grants for OAuthService {
    async fn mcp_url(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<String, Error> {
        OAuthService::mcp_url(self, customer_id, user_id, app_id).await
    }

    async fn mcp_grant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Grant, Error> {
        OAuthService::mcp_grant(self, customer_id, user_id, app_id).await
    }

    async fn export(&self, customer_id: Uuid, user_id: &str, app_id: &str) -> Result<Grant, Error> {
        OAuthService::export(self, customer_id, user_id, app_id).await
    }

    async fn recover_vendor_unauthorized(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: &str,
        can_retry: bool,
        already_retried: bool,
    ) -> Result<Option<Grant>, Error> {
        OAuthService::recover_vendor_unauthorized(
            self,
            customer_id,
            user_id,
            app_id,
            rejected_access_token,
            can_retry,
            already_retried,
        )
        .await
    }

    async fn record_tool_call(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        tool: &str,
        ok: bool,
    ) {
        OAuthService::record_tool_call(self, customer_id, user_id, app_id, tool, ok).await;
    }
}

#[async_trait::async_trait]
impl SlackBots for OAuthService {
    async fn slack_bot(&self, customer_id: Uuid, user_id: &str) -> Result<Option<SlackBot>, Error> {
        OAuthService::slack_bot(self, customer_id, user_id).await
    }

    async fn forget_slack_bot(&self, connection_id: Uuid) -> Result<(), Error> {
        OAuthService::forget_slack_bot(self, connection_id).await
    }
}

#[async_trait::async_trait]
impl Disconnects for OAuthService {
    async fn disconnect(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<bool, Error> {
        OAuthService::disconnect(self, customer_id, user_id, app_id)
            .await
            .map(|disconnected| disconnected.is_some())
    }
}

#[cfg(test)]
mod test;
