//! Grant refresh: for a request, and the keep-alive sweep that refreshes
//! grants before their refresh tokens end.

use chrono::{Duration, Utc};
use connect_registry::{App, ClientRegistration};
use uuid::Uuid;

use connect_core::domain::{
    Error, Grant, vendor,
    vendor::{Patience, Retry, retry_as_asked},
};

use super::{
    OAuthService,
    clients::registration_name,
    grants::{API_ISSUER, base_app_id, grant_outcome},
    models::{Client, RefreshError},
    ports::LockedGrant,
    setup::byo,
};

pub(super) const REFRESH_WINDOW: Duration = Duration::seconds(60);

/// How many due grants one sweep refreshes; the rest wait for the next.
const IDLE_REFRESH_BATCH: i64 = 100;

/// How soon a grant whose refresh the vendor failed is tried again by the
/// keep-alive sweep. A failure with no answer may still have rotated the
/// refresh token at the vendor, and Atlassian takes the old one back only
/// within its ten-minute reuse interval: the next try has to land inside it.
pub(super) const UNSETTLED_RETRY: Duration = Duration::seconds(60);

/// The longest a request waits on a refresh its vendor keeps failing, every
/// try included: each try is cut off here. Under the 30 s Macro's Connect
/// clients wait for an answer, with room for the call the grant is for.
pub const REFRESH_DEADLINE: std::time::Duration = std::time::Duration::from_secs(20);

/// The least time a new refresh try is started with.
const SHORTEST_REFRESH_TRY: std::time::Duration = std::time::Duration::from_secs(2);

#[cfg(not(any(test, feature = "test-support")))]
const REFRESH_BACKOFF: [std::time::Duration; 3] = [
    std::time::Duration::from_millis(250),
    std::time::Duration::from_secs(1),
    std::time::Duration::from_secs(2),
];

/// Tests count the tries, not the pauses.
#[cfg(any(test, feature = "test-support"))]
const REFRESH_BACKOFF: [std::time::Duration; 3] = [
    std::time::Duration::from_millis(10),
    std::time::Duration::from_millis(40),
    std::time::Duration::from_millis(80),
];

/// How long a refresh someone's request waits on keeps trying a vendor that
/// fails: four tries, a Retry-After honoured whenever its try still fits
/// before [`REFRESH_DEADLINE`]. Exa's token endpoint answered two tries five
/// seconds apart with 429s (2026-12-01), and Google's took ten seconds to
/// answer with a 500 (2026-11-25): the shared [`vendor::PATIENCE`] had no
/// try left for either, and the next refresh a minute on worked.
pub const REFRESH_PATIENCE: Patience = Patience {
    backoff: &REFRESH_BACKOFF,
    last_start: REFRESH_DEADLINE.saturating_sub(SHORTEST_REFRESH_TRY),
    longest_wait: REFRESH_DEADLINE,
};

/// Who is waiting on a refresh, which says how long it keeps trying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RefreshFor {
    /// A request: [`REFRESH_PATIENCE`], done by [`REFRESH_DEADLINE`].
    Request,
    /// The keep-alive sweep, which refreshes grant after grant and tries a
    /// failed one again a minute on: [`vendor::PATIENCE`], so one vendor
    /// that fails can't hold the rest past a reuse interval.
    Sweep,
}

/// Gives a grant from an app's MCP server the refresh-by time its app's
/// `refresh_token_expires_in` implies, when the vendor's answer named none
/// and issued a new refresh token (not `previous`, the one it replaces): a
/// refresh token kept from before doesn't roll.
pub(super) fn known_refresh_lifetime(app: &App, previous: Option<&str>, grant: &mut Grant) {
    if grant.refresh_by.is_some() {
        return;
    }
    let (Some(seconds), Some(token)) = (app.refresh_token_expires_in, &grant.refresh_token) else {
        return;
    };
    if previous == Some(token.as_str()) {
        return;
    }
    grant.refresh_by = crate::domain::refresh_by(Utc::now(), Duration::seconds(i64::from(seconds)));
}

impl OAuthService {
    /// Refreshes the grants nobody used while their refresh token ran down:
    /// those past their `refresh_by`, and those whose last refresh the vendor
    /// failed (retried a minute on). Each goes through the same lock and
    /// check as an export, so two sweeps, or a sweep and an export, refresh a
    /// grant once. How many it checked; failures are logged by
    /// `connect.token.keep_alive`, and a transient one is tried again by a
    /// sweep a minute on.
    #[tracing::instrument(
        name = "connect.grants.sweep",
        skip_all,
        fields(due, failed, outcome),
        err
    )]
    pub async fn refresh_idle_grants(&self) -> Result<usize, Error> {
        let due = match self
            .repository
            .grants_due_refresh(Utc::now(), IDLE_REFRESH_BATCH)
            .await
        {
            Ok(due) => due,
            Err(error) => {
                tracing::Span::current().record("outcome", "error");
                return Err(error);
            }
        };
        tracing::Span::current().record("due", due.len());
        let mut failed = 0_usize;
        for grant in &due {
            // Logged by its span.
            if self
                .keep_alive(grant.customer_id, &grant.user_id, &grant.app_id)
                .await
                .is_err()
            {
                failed += 1;
            }
        }
        tracing::Span::current().record("failed", failed);
        tracing::Span::current().record("outcome", "swept");
        Ok(due.len())
    }

    #[tracing::instrument(name = "connect.token.keep_alive", skip_all, fields(app_id = %connect_core::domain::models::log_app_id(app_id), outcome), err)]
    async fn keep_alive(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<(), Error> {
        let result = self
            .load_grant_for(customer_id, user_id, app_id, None, RefreshFor::Sweep)
            .await
            .map(drop);
        // Recorded once, here.
        tracing::Span::current().record("outcome", grant_outcome(&result, "kept"));
        result
    }

    #[tracing::instrument(name = "connect.token.refresh", skip_all, fields(app_id = %app_id, registration_kind, attempts, outcome), err)]
    pub(super) async fn refresh_grant(
        &self,
        locked: &mut dyn LockedGrant,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        grant: &Grant,
        refresh_for: RefreshFor,
    ) -> Result<Grant, RefreshError> {
        let result = self
            .refresh_grant_inner(locked, customer_id, user_id, app_id, grant, refresh_for)
            .await;
        // Recorded once, here: tracing's log output appends every record of
        // a field, so a placeholder outcome would print beside the real one.
        tracing::Span::current().record(
            "outcome",
            match &result {
                Ok(_) => "refreshed",
                Err(RefreshError::InvalidGrant) => "invalid_grant",
                Err(RefreshError::Unavailable { .. }) => "unavailable",
                Err(RefreshError::Other(_)) => "error",
            },
        );
        // infra/stacks/macro-connect/alerts.ts counts these exact messages for refresh outcomes.
        // A vendor that failed rather than refused is its own line: the sweep
        // tries that grant again every minute, so counting each try as a
        // failure would let one vendor outage trip the failure alarm alone.
        match &result {
            Ok(grant) => tracing::info!(
                app_id = %app_id,
                refresh_by = ?grant.refresh_by,
                "grant refresh ok"
            ),
            Err(RefreshError::InvalidGrant) => {
                tracing::info!(app_id = %app_id, reason = "invalid_grant", "grant refresh failed")
            }
            Err(RefreshError::Other(_)) => {
                tracing::info!(app_id = %app_id, reason = "error", "grant refresh failed")
            }
            Err(RefreshError::Unavailable { .. }) => {
                tracing::info!(app_id = %app_id, "grant refresh unavailable")
            }
        }
        result
    }

    /// The vendor's refresh, tried again while its token endpoint fails
    /// rather than refuses, and not before the vendor said to (see
    /// [`retry_as_asked`]), for as long as whoever waits on it allows
    /// ([`RefreshFor`]). A refusal, a success, or any other error ends it at
    /// once. Runs under the grant's lock, so concurrent refreshes of one
    /// grant still wait for this one.
    async fn vendor_refresh(
        &self,
        app: &App,
        client: &Client,
        server_url: Option<&str>,
        grant: &Grant,
        refresh_for: RefreshFor,
    ) -> Result<Grant, RefreshError> {
        let callback_url = self.callback_url(app.id.as_str());
        let (patience, deadline) = match refresh_for {
            RefreshFor::Request => (
                &REFRESH_PATIENCE,
                Some(tokio::time::Instant::now() + REFRESH_DEADLINE),
            ),
            RefreshFor::Sweep => (&vendor::PATIENCE, None),
        };
        let (result, attempts) = retry_as_asked(
            patience,
            || async {
                let refresh = async {
                    match (server_url, app.api.as_ref()) {
                        (Some(server_url), _) => {
                            self.provider
                                .refresh(server_url, &callback_url, client, grant)
                                .await
                        }
                        (None, Some(api)) => self.provider.api_refresh(api, client, grant).await,
                        (None, None) => Err(RefreshError::Other(Error::OAuth)),
                    }
                };
                // A try still out at the deadline is a vendor that didn't
                // answer: unsettled, like its own timeout.
                match deadline {
                    Some(deadline) => tokio::time::timeout_at(deadline, refresh)
                        .await
                        .unwrap_or(Err(RefreshError::Unavailable { retry_after: None })),
                    None => refresh.await,
                }
            },
            |error| match error {
                RefreshError::Unavailable {
                    retry_after: Some(wait),
                } => Retry::After(*wait),
                RefreshError::Unavailable { retry_after: None } => Retry::Backoff,
                _ => Retry::Never,
            },
        )
        .await;
        tracing::Span::current().record("attempts", attempts);
        result
    }

    async fn refresh_grant_inner(
        &self,
        locked: &mut dyn LockedGrant,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        grant: &Grant,
        refresh_for: RefreshFor,
    ) -> Result<Grant, RefreshError> {
        let record = locked.record();
        let issuer = record.issuer.clone().ok_or(RefreshError::InvalidGrant)?;
        let client_id = record.client_id.clone().ok_or(RefreshError::InvalidGrant)?;
        let kind = record.kind.ok_or(RefreshError::InvalidGrant)?;
        tracing::Span::current().record("registration_kind", registration_name(kind));
        let app = self.app(base_app_id(app_id)).map_err(RefreshError::Other)?;
        let client = if kind == ClientRegistration::CustomerApp && byo(app).is_some() {
            // The account's own client. Gone means the grant can't refresh.
            let tenant = locked
                .tenant(customer_id, user_id, app.id.as_str())
                .await
                .map_err(RefreshError::Other)?
                .ok_or(RefreshError::InvalidGrant)?
                .tenant;
            let record = locked
                .tenant_client(customer_id, app.id.as_str(), &tenant, &client_id)
                .await
                .map_err(RefreshError::Other)?
                .ok_or(RefreshError::InvalidGrant)?;
            self.open_tenant_client(customer_id, app.id.as_str(), &tenant, &record)
                .await
                .map_err(RefreshError::Other)?
        } else {
            self.client_for(customer_id, kind, &issuer, app_id, &client_id, Some(locked))
                .await
                .map_err(|error| match error {
                    Error::NeedsReauth => RefreshError::InvalidGrant,
                    other => RefreshError::Other(other),
                })?
        };
        let server_url = if issuer == API_ISSUER {
            None
        } else {
            Some(
                self.server_url(app, customer_id, user_id, Some(locked))
                    .await
                    .map_err(RefreshError::Other)?,
            )
        };
        let mut refreshed = self
            .vendor_refresh(app, &client, server_url.as_deref(), grant, refresh_for)
            .await?;
        if server_url.is_some() {
            known_refresh_lifetime(app, grant.refresh_token.as_deref(), &mut refreshed);
        }
        let envelope = self
            .cipher
            .seal(
                customer_id,
                locked.record().stored.connection_id,
                &refreshed,
            )
            .await
            .map_err(RefreshError::Other)?;
        locked
            .save(&envelope, &refreshed.scopes)
            .await
            .map_err(RefreshError::Other)?;
        Ok(refreshed)
    }
}
