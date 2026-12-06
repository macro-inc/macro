//! [`GuestCommandBus`] over Redis: commands ride the runtime bus
//! (`agent-harness.runtime-commands`) to every replica and the one holding
//! the socket sends them; what becomes of a command is published on its own
//! channel for whoever waits on it.

use agent_harness::outbound::forward::COMMAND_CHANNEL;
use futures::StreamExt as _;
use futures::stream::BoxStream;
use hosted_runtimes::domain::guest::command::{CommandEvent, GuestCommandBus, GuestPresence};
use hosted_runtimes::domain::ids::ComputerId;
use redis::AsyncCommands as _;
use teammate_guest_protocol::frame::Envelope;
use uuid::Uuid;

use crate::runtime_commands::RuntimeBusError;

/// A command for the replica holding a guest's socket, on the runtime bus.
/// Its field names appear in no other bus event. The envelope can carry
/// credentials or a presigned URL: never log it.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct ForwardGuestCommand {
    /// The replica the presence row names; every other one ignores it.
    pub(crate) guest_command_replica: Uuid,
    pub(crate) guest_computer_id: ComputerId,
    /// The socket presence named, so a newer one isn't sent a command
    /// routed to the old.
    pub(crate) guest_connection: Uuid,
    pub(crate) envelope: Envelope,
}

/// The Redis channel command `id`'s events are published on.
fn event_channel(id: Uuid) -> String {
    format!("agent-harness.guest-command.{id}")
}

/// [`GuestCommandBus`] over the runtime bus's Redis.
pub(crate) struct RedisGuestCommandBus {
    redis: redis::Client,
}

impl RedisGuestCommandBus {
    pub(crate) fn new(redis: redis::Client) -> Self {
        Self { redis }
    }
}

impl GuestCommandBus for RedisGuestCommandBus {
    type Err = RuntimeBusError;

    async fn forward(
        &self,
        computer_id: ComputerId,
        presence: &GuestPresence,
        envelope: Envelope,
    ) -> Result<(), RuntimeBusError> {
        let request = ForwardGuestCommand {
            guest_command_replica: presence.replica.as_uuid(),
            guest_computer_id: computer_id,
            guest_connection: presence.connection.as_uuid(),
            envelope,
        };
        self.redis
            .get_multiplexed_async_connection()
            .await?
            .publish::<_, _, ()>(COMMAND_CHANNEL, serde_json::to_string(&request)?)
            .await?;
        Ok(())
    }

    async fn subscribe(
        &self,
        id: Uuid,
    ) -> Result<BoxStream<'static, CommandEvent>, RuntimeBusError> {
        let mut subscriber = self.redis.get_async_pubsub().await?;
        subscriber.subscribe(event_channel(id)).await?;
        Ok(subscriber
            .into_on_message()
            .filter_map(|message| async move {
                let payload: String = message
                    .get_payload()
                    .inspect_err(|error| tracing::warn!(error = ?error, "dropping a malformed guest command event"))
                    .ok()?;
                serde_json::from_str(&payload)
                    .inspect_err(|error| tracing::warn!(error = ?error, "dropping a malformed guest command event"))
                    .ok()
            })
            .boxed())
    }

    async fn publish(&self, id: Uuid, event: &CommandEvent) -> Result<(), RuntimeBusError> {
        self.redis
            .get_multiplexed_async_connection()
            .await?
            .publish::<_, _, ()>(event_channel(id), serde_json::to_string(event)?)
            .await?;
        Ok(())
    }
}
