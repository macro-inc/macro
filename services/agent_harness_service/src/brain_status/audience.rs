//! [`ActivityAudience`] and [`TasksAudience`] from Postgres and the
//! connection gateway: the agent's computer and its screen sockets, its 1:1
//! direct messages, and who has each open.

use std::sync::Arc;

use channels_core::dm::OneToOneDms;
use computer_screen_core::ports::ScreenRepo as _;
use computer_screen_core::service::SESSION_FRESH_FOR;
use computer_screen_outbound::pg::PgScreenRepo;
use connection_gateway_client::client::ConnectionGatewayClient;
use connection_gateway_client::models::UniqueMessage;
use entity_kind::EntityType;
use hosted_runtimes_core::agent::ComputerAgents as _;
use hosted_runtimes_outbound::pg::PgComputerAgents;
use macro_user_id::user_id::MacroUserIdStr;
use serde::Serialize;
use sqlx::PgPool;
use team_agents_core::activity::DirectMessageViewers;
use team_agents_core::tasks_changed::DmTasksPush;
use team_agents_core::tasks_changed::TasksAudience;
use uuid::Uuid;
use {team_agents_core::activity::ActivityAudience, team_agents_core::activity::DmPush};

#[cfg(test)]
mod test;

/// The realtime message a changed line goes out as.
pub(crate) const DM_ACTIVITY_MESSAGE: &str = "team_agent_activity";

/// The realtime message that tells a DM's viewers the agent's tasks changed.
pub(crate) const DM_TASKS_CHANGED_MESSAGE: &str = "team_agent_tasks_changed";

/// The most 1:1 direct messages of one agent looked at per report, the
/// most recently updated first: each costs a gateway lookup.
const MAX_DIRECT_MESSAGES: u16 = 64;

/// Why the audience couldn't be read or reached.
#[derive(Debug, thiserror::Error)]
pub(crate) enum AudienceError {
    #[error("could not read the agent's computer")]
    Computer(#[source] hosted_runtimes_outbound::pg::PgComputerError),
    #[error("could not read the computer's screens")]
    Screens(#[source] computer_screen_outbound::pg::PgScreenError),
    #[error("could not read the agent's direct messages: {0:?}")]
    DirectMessages(rootcause::Report),
    #[error("could not encode the pushed message")]
    Encode(#[source] serde_json::Error),
    #[error("the connection gateway failed")]
    Gateway(#[source] anyhow::Error),
    /// The gateway named a viewer that isn't a user id; the value is not
    /// repeated.
    #[error("the connection gateway named a malformed viewer")]
    MalformedViewer,
}

/// The audience this process reads; `Dms` are the channels' 1:1 direct
/// messages.
pub(crate) struct HarnessActivityAudience<Dms> {
    computers: PgComputerAgents,
    screens: PgScreenRepo,
    dms: Dms,
    gateway: Arc<ConnectionGatewayClient>,
}

impl<Dms: OneToOneDms> HarnessActivityAudience<Dms> {
    pub(crate) fn new(pool: PgPool, dms: Dms, gateway: Arc<ConnectionGatewayClient>) -> Self {
        Self {
            computers: PgComputerAgents::new(pool.clone()),
            screens: PgScreenRepo::new(pool),
            dms,
            gateway,
        }
    }
}

impl<Dms: OneToOneDms> DirectMessageViewers for HarnessActivityAudience<Dms> {
    type Err = AudienceError;

    async fn direct_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, AudienceError> {
        self.dms
            .one_to_one_dms(agent, MAX_DIRECT_MESSAGES)
            .await
            .map_err(|error| {
                AudienceError::DirectMessages(rootcause::Report::new(error).into_dynamic())
            })
    }

    async fn viewers(&self, channel: Uuid) -> Result<Vec<MacroUserIdStr<'static>>, AudienceError> {
        let viewers = self
            .gateway
            .track_entity_users(EntityType::Channel.with_entity_string(channel.to_string()))
            .await
            .map_err(AudienceError::Gateway)?;
        viewers
            .into_iter()
            .map(|viewer| {
                MacroUserIdStr::try_from(viewer).map_err(|_| AudienceError::MalformedViewer)
            })
            .collect()
    }
}

impl<Dms: OneToOneDms> ActivityAudience for HarnessActivityAudience<Dms> {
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

    async fn push(&self, pushes: Vec<DmPush>) -> Result<(), AudienceError> {
        let pushes = pushes
            .into_iter()
            .map(|push| (push.users, push.activity))
            .collect();
        self.send(DM_ACTIVITY_MESSAGE, pushes).await
    }
}

impl<Dms: OneToOneDms> TasksAudience for HarnessActivityAudience<Dms> {
    async fn push_tasks_changed(&self, pushes: Vec<DmTasksPush>) -> Result<(), AudienceError> {
        let pushes = pushes
            .into_iter()
            .map(|push| (push.users, push.message))
            .collect();
        self.send(DM_TASKS_CHANGED_MESSAGE, pushes).await
    }
}

impl<Dms> HarnessActivityAudience<Dms> {
    /// Send each content to its users as `message_type`, in one gateway call.
    async fn send<Content: Serialize>(
        &self,
        message_type: &str,
        pushes: Vec<(Vec<MacroUserIdStr<'static>>, Content)>,
    ) -> Result<(), AudienceError> {
        let mut messages = Vec::new();
        for (users, content) in pushes {
            let content = serde_json::to_value(&content).map_err(AudienceError::Encode)?;
            for user in users {
                messages.push(UniqueMessage {
                    message_content: content.clone(),
                    entity: EntityType::User.with_entity_string(user.into()),
                    message_type: message_type.to_owned(),
                });
            }
        }
        self.gateway
            .batch_send_unique_messages(messages)
            .await
            .map_err(AudienceError::Gateway)?;
        Ok(())
    }
}
