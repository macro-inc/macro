use super::redis::post_messages;
use crate::config::Config;
use crate::constants::DEFAULT_TIMEOUT_THRESHOLD;
use crate::context::ApiContext;
use crate::model::connection::StoredConnectionEntity;
use crate::model::message::Message;
use crate::model::sender::MessageReceipt;
use crate::service::connection::SendOutcome;
use anyhow::Result;
use entity_kind::{Entity, EntityType};
use futures::future::join_all;
use redis::aio::MultiplexedConnection;
use std::collections::HashMap;
use std::time::Instant;

/// Maximum number of remote connection publishes sent in a single Redis
/// pipeline round-trip. Keeps individual pipeline payloads bounded while
/// eliminating per-connection command queueing on the shared connection.
const REDIS_PUBLISH_PIPELINE_CHUNK: usize = 128;

pub struct Delivery {
    pub user_id: String,
    pub active: bool,
}

/// The publishes of one send that failed.
#[derive(Debug)]
struct PublishFailures<'a> {
    failed: usize,
    first: &'a anyhow::Error,
}

/// The failures among `results`, counted so a send logs them once: a send to
/// an entity with many entries otherwise logs a line per entry when Redis
/// stalls.
fn publish_failures(results: &[Result<Delivery>]) -> Option<PublishFailures<'_>> {
    let mut errors = results.iter().filter_map(|result| result.as_ref().err());
    let first = errors.next()?;
    Some(PublishFailures {
        failed: 1 + errors.count(),
        first,
    })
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

    let instant = Instant::now();
    let connections = api_context
        .connection_manager
        .get_entries_by_entity(entity)
        .await?;

    tracing::trace!(
        "fetched {} connections in {:?}",
        connections.len(),
        instant.elapsed()
    );

    tracing::trace!("sending message to {} connections", connections.len());

    let local_connections: Vec<&StoredConnectionEntity> = connections
        .iter()
        .filter(|connection| {
            api_context
                .connection_manager
                .has_connection(&connection.connection_id)
        })
        .collect();

    let remote_connections: Vec<&StoredConnectionEntity> = connections
        .iter()
        .filter(|connection| {
            !api_context
                .connection_manager
                .has_connection(&connection.connection_id)
        })
        .collect();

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
        remote_publish_failures = tracing::field::Empty,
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

    let remote_chunks: Vec<Vec<&StoredConnectionEntity>> = remote_connections
        .chunks(REDIS_PUBLISH_PIPELINE_CHUNK)
        .map(<[&StoredConnectionEntity]>::to_vec)
        .collect();

    let remote_send_futures = remote_chunks.into_iter().map(|chunk| {
        let message = message.clone();
        let redis_connection = redis_connection.clone();
        async move {
            let instant = Instant::now();
            let connection_ids: Vec<&str> = chunk
                .iter()
                .map(|connection| connection.connection_id.as_str())
                .collect();

            match post_messages(redis_connection, message, &connection_ids).await {
                Ok(()) => {
                    tracing::trace!(
                        count = chunk.len(),
                        elapsed = ?instant.elapsed(),
                        "sent message batch to remote connections through redis"
                    );
                    chunk
                        .into_iter()
                        .map(|connection| {
                            Ok(Delivery {
                                user_id: connection.user_id.clone(),
                                active: connection
                                    .is_active_in_threshold(Some(DEFAULT_TIMEOUT_THRESHOLD)),
                            })
                        })
                        .collect::<Vec<Result<Delivery>>>()
                }
                Err(error) => {
                    let msg = error.to_string();
                    let mut out = Vec::with_capacity(chunk.len());
                    out.push(Err(error));
                    for _ in 1..chunk.len() {
                        out.push(Err(anyhow::anyhow!("{msg}")));
                    }
                    out
                }
            }
        }
    });

    // Independent per connection, so they are joined rather than tried: one
    // connection refusing a message is now an ordinary outcome (a saturated
    // queue is ejected), and it must not cancel delivery to the healthy
    // connections beside it or discard the receipts they produced.
    let local_results = join_all(local_send_futures).await;
    let remote_results: Vec<Result<Delivery>> = join_all(remote_send_futures)
        .await
        .into_iter()
        .flatten()
        .collect();
    if let Some(failures) = publish_failures(&remote_results) {
        tracing::Span::current().record("remote_publish_failures", failures.failed);
        tracing::error!(
            error = ?failures.first,
            failed = failures.failed,
            remote_connection_count = remote_results.len(),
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

#[cfg(test)]
mod test;
