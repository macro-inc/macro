use super::redis::post_message;
use crate::config::Config;
use crate::constants::DEFAULT_TIMEOUT_THRESHOLD;
use crate::context::ApiContext;
use crate::model::connection::StoredConnectionEntity;
use crate::model::message::{Message, record_span_error};
use crate::model::sender::MessageReceipt;
use crate::service::connection::{Partitioned, SendOutcome};
use crate::service::redis::MessageWithConnection;
use anyhow::Result;
use futures::future::join_all;
use model_entity::{Entity, EntityType};
use redis::aio::MultiplexedConnection;
use std::collections::HashMap;
use std::time::Instant;
use tracing::Instrument;

pub struct Delivery {
    pub user_id: String,
    pub active: bool,
}

// A user entity's id is an email: record only a non-user entity's id.
#[tracing::instrument(
    skip_all,
    fields(
        entity_type = entity.entity_type.as_ref(),
        entity_id = (entity.entity_type != EntityType::User).then_some(entity.entity_id.as_ref()),
        message_type = %message.message_type,
        message_bytes = i64::try_from(message.data.len()).unwrap_or(i64::MAX),
    ),
    err
)]
pub async fn send_message_to_entity<Ctx>(
    ctx: Ctx,
    entity: &Entity<'_>,
    message: Message,
    redis_connection: MultiplexedConnection,
) -> Result<Vec<MessageReceipt>>
where
    Ctx: AsRef<ApiContext> + AsRef<Config> + Copy,
{
    tracing::trace!("sending message to entity");
    let api_context: &ApiContext = ctx.as_ref();

    let manager = &api_context.connection_manager;
    // Each phase span is dropped once its work is done, so it ends there and
    // not when the relay that follows does.
    let connections = {
        let read = tracing::info_span!(
            "connection_gateway.read_entity_rows",
            row_count = tracing::field::Empty,
            otel.status_code = tracing::field::Empty,
            otel.status_description = tracing::field::Empty,
        );
        let read_rows = manager
            .get_entries_by_entity(entity)
            .instrument(read.clone())
            .await;
        match &read_rows {
            Ok(rows) => {
                read.record("row_count", rows.len());
            }
            Err(error) => record_span_error(&read, error),
        }
        read_rows?
    };

    let (local_connections, other_connections): (Vec<&StoredConnectionEntity>, Vec<_>) =
        connections
            .iter()
            .partition(|connection| manager.has_connection(&connection.connection_id));
    // Rows a dead instance left behind have no socket anywhere: relaying to
    // them published the message once per row, for no one, and counted the
    // row as a delivery. Some of them are queued for the pruner, within its
    // per-send and queue bounds; the send never waits on it.
    let remote_connections = {
        let skip = tracing::info_span!(
            "connection_gateway.skip_orphaned_rows",
            orphaned_connection_count = tracing::field::Empty,
            orphaned_queued_count = tracing::field::Empty,
            registry_snapshot_fresh = tracing::field::Empty,
        );
        skip.in_scope(|| {
            let Partitioned {
                orphaned,
                live,
                snapshot_fresh,
            } = manager.partition_orphaned(other_connections);
            let queued = manager.queue_orphaned_entries(&orphaned);
            skip.record("orphaned_connection_count", orphaned.len());
            skip.record("orphaned_queued_count", queued);
            skip.record("registry_snapshot_fresh", snapshot_fresh);
            live
        })
    };

    Ok(send_messages_to_connections(
        api_context,
        local_connections,
        remote_connections,
        message,
        redis_connection,
    )
    .await)
}

#[tracing::instrument(
    skip_all,
    fields(
        local_connection_count = local_connections.len(),
        remote_connection_count = remote_connections.len(),
        relay_failed_count = tracing::field::Empty,
    )
)]
async fn send_messages_to_connections(
    api_context: &ApiContext,
    local_connections: Vec<&StoredConnectionEntity>,
    remote_connections: Vec<&StoredConnectionEntity>,
    message: Message,
    redis_connection: MultiplexedConnection,
) -> Vec<MessageReceipt> {
    let local_send_futures = local_connections.into_iter().map(|connection| {
        let message = message.clone();

        async move {
            let instant = Instant::now();
            let active = matches!(
                api_context
                    .connection_manager
                    .send_message(connection.connection_id.as_str(), message.clone())
                    .await,
                Ok(SendOutcome::Queued)
            ) && connection.is_active_in_threshold(Some(DEFAULT_TIMEOUT_THRESHOLD));

            tracing::trace!(
                "sent message to connection directly in {:?}",
                instant.elapsed()
            );

            let delivery = Delivery {
                user_id: connection.user_id.clone(),
                active,
            };

            Ok::<Delivery, anyhow::Error>(delivery)
        }
    });

    let remote_connection_count = remote_connections.len();
    let remote_send_futures = remote_connections.into_iter().map(|connection| {
        let message = message.clone();
        let redis_connection = redis_connection.clone();
        async move {
            let instant = Instant::now();
            let active = connection.is_active_in_threshold(Some(DEFAULT_TIMEOUT_THRESHOLD));

            post_message(
                redis_connection,
                MessageWithConnection {
                    message: message.clone(),
                    connection_id: connection.connection_id.clone(),
                },
            )
            .await?;

            tracing::trace!(
                "sent message to connection through redis in {:?}",
                instant.elapsed()
            );

            let delivery = Delivery {
                user_id: connection.user_id.clone(),
                active,
            };

            Ok::<Delivery, anyhow::Error>(delivery)
        }
    });

    // Independent per connection, so they are joined rather than tried: one
    // connection refusing a message is now an ordinary outcome (a saturated
    // queue is ejected), and it must not cancel delivery to the healthy
    // connections beside it or discard the receipts they produced.
    let local_results = join_all(local_send_futures).await;
    let remote_results = join_all(remote_send_futures).await;

    // One line per send, not per connection: when the relay is down, every
    // connection fails the same way.
    let mut relay_errors = remote_results
        .iter()
        .filter_map(|result| result.as_ref().err());
    if let Some(first_error) = relay_errors.next() {
        let failed = 1 + relay_errors.count();
        tracing::Span::current().record("relay_failed_count", failed);
        tracing::error!(
            error = ?first_error,
            failed,
            attempted = remote_connection_count,
            "failed to publish message to redis"
        );
    }

    let mut receipts: HashMap<String, MessageReceipt> = HashMap::new();

    for delivery in local_results
        .into_iter()
        .chain(remote_results.into_iter())
        .filter_map(std::result::Result::ok)
    {
        if let Some(receipt) = receipts.get_mut(&delivery.user_id) {
            receipt.delivery_count += 1;
            receipt.active = receipt.active || delivery.active;
        } else {
            receipts.insert(
                delivery.user_id.clone(),
                MessageReceipt {
                    user_id: delivery.user_id,
                    delivery_count: 1,
                    active: delivery.active,
                },
            );
        }
    }

    receipts.into_values().collect()
}
