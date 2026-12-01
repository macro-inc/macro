//! [`ActivityAudience`] from Postgres and the connection gateway: the
//! agent's computer and its screen sockets, its 1:1 direct messages, and
//! who has each open.

use std::sync::Arc;

use computer_screen::domain::ports::ScreenRepo as _;
use computer_screen::domain::service::SESSION_FRESH_FOR;
use computer_screen::outbound::pg::PgScreenRepo;
use connection_gateway_client::client::ConnectionGatewayClient;
use hosted_runtimes::domain::agent::ComputerAgents as _;
use hosted_runtimes::outbound::pg::PgComputerAgents;
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use sqlx::PgPool;
use team_agents::domain::activity::{ActivityAudience, DmActivity};
use uuid::Uuid;

/// The realtime message a changed line goes out as.
const DM_ACTIVITY_MESSAGE: &str = "team_agent_activity";

/// The most 1:1 direct messages of one agent looked at per report, the
/// most recently updated first: each costs a gateway lookup.
const MAX_DIRECT_MESSAGES: u16 = 64;

/// Why the audience couldn't be read or reached.
#[derive(Debug, thiserror::Error)]
pub(crate) enum AudienceError {
    #[error("could not read the agent's computer")]
    Computer(#[source] hosted_runtimes::outbound::pg::PgComputerError),
    #[error("could not read the computer's screens")]
    Screens(#[source] computer_screen::outbound::pg::PgScreenError),
    #[error("could not read the agent's direct messages")]
    DirectMessages(#[source] sqlx::Error),
    #[error("could not encode the pushed line")]
    Encode(#[source] serde_json::Error),
    #[error("the connection gateway failed: {0}")]
    Gateway(String),
}

/// The audience this process reads.
pub(crate) struct HarnessActivityAudience {
    pool: PgPool,
    computers: PgComputerAgents,
    screens: PgScreenRepo,
    gateway: Arc<ConnectionGatewayClient>,
}

impl HarnessActivityAudience {
    pub(crate) fn new(pool: PgPool, gateway: Arc<ConnectionGatewayClient>) -> Self {
        Self {
            computers: PgComputerAgents::new(pool.clone()),
            screens: PgScreenRepo::new(pool.clone()),
            pool,
            gateway,
        }
    }
}

impl ActivityAudience for HarnessActivityAudience {
    type Err = AudienceError;

    async fn screen_watched(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<bool, AudienceError> {
        let Some(computer) = self
            .computers
            .computer_for_agent(team_id, agent)
            .await
            .map_err(AudienceError::Computer)?
        else {
            return Ok(false);
        };
        // An open socket seen within the freshness window, or a drive.
        let in_use = self
            .screens
            .computers_in_use(&[computer], SESSION_FRESH_FOR)
            .await
            .map_err(AudienceError::Screens)?;
        Ok(!in_use.is_empty())
    }

    async fn direct_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, AudienceError> {
        channels::outbound::pg_channels_repo::one_to_one_dms::one_to_one_dms(
            &self.pool,
            agent,
            MAX_DIRECT_MESSAGES,
        )
        .await
        .map_err(AudienceError::DirectMessages)
    }

    async fn viewers(&self, channel: Uuid) -> Result<Vec<String>, AudienceError> {
        self.gateway
            .track_entity_users(EntityType::Channel.with_entity_string(channel.to_string()))
            .await
            .map_err(|error| AudienceError::Gateway(error.to_string()))
    }

    async fn push(&self, users: Vec<String>, activity: &DmActivity) -> Result<(), AudienceError> {
        let message = serde_json::to_value(activity).map_err(AudienceError::Encode)?;
        let targets = users
            .into_iter()
            .map(|user| EntityType::User.with_entity_string(user))
            .collect();
        self.gateway
            .batch_send_message(DM_ACTIVITY_MESSAGE.to_owned(), message, targets)
            .await
            .map_err(|error| AudienceError::Gateway(error.to_string()))?;
        Ok(())
    }
}
