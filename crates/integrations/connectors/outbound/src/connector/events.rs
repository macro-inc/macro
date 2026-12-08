//! The connector's pushed grant events: verified against its keys, fetched
//! from its `GET /jwks.json` on the configured API origin
//! (`connector_client::keys`, never pinned), then applied to `connector_grants` in the
//! grant's own order (`seq`), so a redelivery or a late event changes
//! nothing.

use super::access::ConnectorAccess;
use super::grants::GrantStatus;
use connector_client::jose::JwkSet;
use connector_client::keys::{ConnectorKeys, KeysOptions};
use connector_client::set::{GrantEvent, SetVerifier};
use connectors_core::service::{ConnectorEventsService, EventRefusal};
use rootcause::Report;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// [`ConnectorEventsService`] over the grants table.
#[derive(Clone)]
pub struct ConnectorEvents {
    verifier: Arc<SetVerifier>,
    keys: Arc<ConnectorKeys>,
    access: Arc<ConnectorAccess>,
}

impl ConnectorEvents {
    /// Events for `access`'s client, verified against the keys at
    /// `{api origin}/jwks.json`.
    pub(crate) fn new(access: Arc<ConnectorAccess>) -> Result<Self, Report> {
        let config = access.config();
        let url = config.api_url.join("jwks.json").map_err(Report::new)?;
        let keys = ConnectorKeys::new(url, KeysOptions::default()).map_err(Report::new)?;
        Ok(Self::with_keys(keys, access))
    }

    /// Events verified against `keys`.
    pub(crate) fn with_keys(keys: ConnectorKeys, access: Arc<ConnectorAccess>) -> Self {
        let config = access.config();
        let verifier = SetVerifier::new(
            JwkSet::default(),
            config.issuer.as_str().trim_end_matches('/'),
            config.client_id.clone(),
        );
        Self {
            verifier: Arc::new(verifier),
            keys: Arc::new(keys),
            access,
        }
    }
}

impl ConnectorEventsService for ConnectorEvents {
    #[tracing::instrument(name = "connector.event", skip_all, fields(grant_id = tracing::field::Empty, seq = tracing::field::Empty, applied = tracing::field::Empty), err)]
    async fn receive(&self, token: &[u8]) -> Result<(), EventRefusal> {
        let kid = SetVerifier::kid_of(token)
            .map_err(|error| EventRefusal::Invalid { code: error.code() })?;
        // No usable key set (none ever fetched, or the last good one too
        // old): refuse as a failure, so the connector delivers it again.
        let keys = self
            .keys
            .for_kid(&kid)
            .await
            .map_err(|error| EventRefusal::Failed(Report::new(error).into_dynamic()))?;
        let event = self
            .verifier
            .verify_with(&keys, token)
            .map_err(|error| EventRefusal::Invalid { code: error.code() })?;
        let span = tracing::Span::current();
        span.record("grant_id", event.grant_id.as_str());
        span.record("seq", event.seq);
        let grants = self.access.grants();
        let applied = match event.event {
            GrantEvent::NeedsReauth => {
                grants
                    .set_status(&event.grant_id, GrantStatus::NeedsReauth, Some(event.seq))
                    .await
            }
            GrantEvent::Active => {
                grants
                    .set_status(&event.grant_id, GrantStatus::Active, Some(event.seq))
                    .await
            }
            GrantEvent::Revoked { .. } => {
                self.access.drop_token(&event.grant_id);
                grants
                    .delete(&event.grant_id)
                    .await
                    .map(|user| user.is_some())
            }
        }
        .map_err(EventRefusal::Failed)?;
        span.record("applied", applied);
        Ok(())
    }
}
