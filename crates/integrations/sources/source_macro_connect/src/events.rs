//! The connector's pushed grant events: verified against its keys, fetched
//! from its `GET /jwks.json` on the configured API origin
//! (`connector_client::keys`, never pinned), then applied to `connector_grants` in the
//! grant's own order (`seq`), so a redelivery or a late event changes
//! nothing.

use super::access::ConnectorAccess;
use super::grants::GrantStatus;
use connector_client::keys::ConnectorKeys;
use connector_client::set::{GrantEvent, SetVerifier};
use rootcause::Report;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// Why a pushed event was not accepted.
#[derive(Debug, thiserror::Error)]
pub enum EventRefusal {
    /// The event does not verify; `code` is RFC 8935's `err`.
    #[error("refused event: {code}")]
    Invalid {
        /// `invalid_request`, `invalid_key`, `invalid_issuer` or
        /// `invalid_audience`.
        code: &'static str,
    },
    /// Applying it failed; the connector delivers it again.
    #[error("could not apply the event: {0:?}")]
    Failed(Report),
}

/// The connector service's pushed grant events (RFC 8417 Security Event
/// Tokens, delivered per RFC 8935), as the events route takes them.
pub trait ReceiveEvents: Send + Sync + 'static {
    /// Verify one pushed event and apply it. Applying is idempotent: the
    /// connector redelivers until it is accepted.
    fn receive(&self, token: &[u8]) -> impl Future<Output = Result<(), EventRefusal>> + Send;
}

/// The connector's pushed grant events, applied to the grants table.
#[derive(Clone)]
pub struct ConnectorEvents {
    verifier: Arc<SetVerifier>,
    keys: Arc<ConnectorKeys>,
    access: Arc<ConnectorAccess>,
}

impl ConnectorEvents {
    /// Events for `access`'s client, verified against the keys at
    /// `{api origin}/jwks.json`.
    pub fn new(access: Arc<ConnectorAccess>) -> Result<Self, Report> {
        let config = access.config();
        let url = config.api_url.join("jwks.json").map_err(Report::new)?;
        let keys = ConnectorKeys::new(url).map_err(Report::new)?;
        Ok(Self::with_keys(keys, access))
    }

    /// Events verified against `keys`.
    pub fn with_keys(keys: ConnectorKeys, access: Arc<ConnectorAccess>) -> Self {
        let config = access.config();
        let verifier = SetVerifier::new(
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

impl ReceiveEvents for ConnectorEvents {
    #[tracing::instrument(name = "connector.event", skip_all, fields(grant_id = tracing::field::Empty, seq = tracing::field::Empty, applied = tracing::field::Empty), err)]
    async fn receive(&self, token: &[u8]) -> Result<(), EventRefusal> {
        let kid = SetVerifier::kid_of(token)
            .map_err(|error| EventRefusal::Invalid { code: error.code() })?;
        // No key set ever fetched: refuse as a failure, so the connector
        // delivers it again.
        let keys = self
            .keys
            .for_kid(&kid)
            .await
            .map_err(|error| EventRefusal::Failed(Report::new(error).into_dynamic()))?;
        let event = self
            .verifier
            .verify(&keys, token)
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
