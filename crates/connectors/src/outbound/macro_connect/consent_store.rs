//! Connect consents in flight, in Redis.

use crate::domain::consent::PendingConsent;
use crate::domain::models::ConnectorId;
use crate::domain::ports::PendingConsentStore;
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;
use redis::AsyncCommands;
use rootcause::Report;
use std::sync::Arc;

const KEY_PREFIX: &str = "connectors:connect_consent:";
/// How long a consent waits for its callback: as long as a native sign-in.
const TTL_SECONDS: u64 = 600;

/// A pending consent as stored.
#[derive(serde::Serialize, serde::Deserialize)]
struct StoredConsent {
    user: String,
    app: String,
}

/// Redis-backed [`PendingConsentStore`] with a 10-minute TTL; taking is
/// `GETDEL`, so each consent is taken at most once.
#[derive(Clone)]
pub(crate) struct RedisConsentStore {
    client: Arc<redis::Client>,
}

impl RedisConsentStore {
    /// A store over an existing Redis client.
    pub(crate) fn new(client: Arc<redis::Client>) -> Self {
        Self { client }
    }

    async fn connection(&self) -> Result<redis::aio::MultiplexedConnection, Report> {
        Ok(self.client.get_multiplexed_async_connection().await?)
    }
}

#[async_trait::async_trait]
impl PendingConsentStore for RedisConsentStore {
    #[tracing::instrument(skip_all, err)]
    async fn save(&self, id: &str, consent: &PendingConsent) -> Result<(), Report> {
        let value = serde_json::to_string(&StoredConsent {
            user: consent.user.as_ref().to_owned(),
            app: consent.app.as_str().to_owned(),
        })?;
        self.connection()
            .await?
            .set_ex::<_, _, ()>(format!("{KEY_PREFIX}{id}"), value, TTL_SECONDS)
            .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn take(&self, id: &str) -> Result<Option<PendingConsent>, Report> {
        let value: Option<String> = self
            .connection()
            .await?
            .get_del(format!("{KEY_PREFIX}{id}"))
            .await?;
        let Some(value) = value else {
            return Ok(None);
        };

        let stored: StoredConsent = serde_json::from_str(&value)?;
        Ok(Some(PendingConsent {
            user: MacroUserIdStr::parse_from_str(&stored.user)
                .map_err(|error| rootcause::report!("stored consent has a bad user: {error}"))?
                .into_owned(),
            app: ConnectorId::parse(&stored.app).map_err(Report::new)?,
        }))
    }
}
