//! The connector's pushed grant events: verified against its pinned keys
//! (`connector_client::set`), then applied to `connector_grants` in the
//! grant's own order (`seq`), so a redelivery or a late event changes
//! nothing.

use super::access::ConnectorAccess;
use super::grants::GrantStatus;
use connector_client::jose::JwkSet;
use connector_client::set::{GrantEvent, SetVerifier};
use connectors_core::service::{ConnectorEventsService, EventRefusal};
use std::sync::Arc;

#[cfg(test)]
mod test;

/// [`ConnectorEventsService`] over the grants table.
#[derive(Clone)]
pub struct ConnectorEvents {
    verifier: Arc<SetVerifier>,
    access: Arc<ConnectorAccess>,
}

impl ConnectorEvents {
    pub(crate) fn new(keys: JwkSet, access: Arc<ConnectorAccess>) -> Self {
        let config = access.config();
        let verifier = SetVerifier::new(
            keys,
            config.issuer.as_str().trim_end_matches('/'),
            config.client_id.clone(),
        );
        Self {
            verifier: Arc::new(verifier),
            access,
        }
    }
}

impl ConnectorEventsService for ConnectorEvents {
    #[tracing::instrument(name = "connector.event", skip_all, fields(grant_id = tracing::field::Empty, seq = tracing::field::Empty, applied = tracing::field::Empty), err)]
    async fn receive(&self, token: &[u8]) -> Result<(), EventRefusal> {
        let event = self
            .verifier
            .verify(token)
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
