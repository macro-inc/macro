use crate::{
    config::Config,
    constants::SLOW_WEBSOCKET_OPERATION_THRESHOLD,
    context::{ApiContext, AppState, AuthorizationService},
    model::{
        connection::ConnectionContext,
        message::{OutgoingMessage, record_span_error},
        tracking::EntityConnectionExt,
    },
    service::{connection::AddConnectionError, entity_grants::EntityGrants},
};
use anyhow::Result;
use axum::{
    Router,
    extract::{
        State,
        ws::{Message as AxumWebsocketMessage, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::IntoResponse,
    routing::get,
};
use futures::{
    FutureExt,
    sink::SinkExt,
    stream::{SplitSink, StreamExt},
};
use macro_authorization::{MacroAuthorizationExtractor, UserOrInternal, UserOrInternalEntity};
use macro_user_id::user_id::MacroUserIdStr;
use messages::handle_websocket_stream;
use model::user::UserContext;
use model_entity::EntityType;
use std::sync::Arc;
use tokio::sync::mpsc::Receiver;
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

mod messages;

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(ws_handler))
}

/// Handle upgrading the https connection to a websocket connection
///
/// The span records whether a user or an internal service connects, not
/// which user: a user id is an email.
#[tracing::instrument(
    skip(ws, authorization, ctx, config),
    fields(actor.kind = actor_kind(authorization.acting_entity()))
)]
pub async fn ws_handler(
    ws: WebSocketUpgrade,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    State(ctx): State<ApiContext>,
    State(config): State<Arc<Config>>,
) -> impl IntoResponse {
    let macro_user_id = authorization.authorization.user.macro_user_id.clone();
    let user_context = authorization.authorization.user.user_context.clone();
    // Only the person's own client counts as them being around, not an API
    // token, an agent or an internal service connecting for them.
    let seen = authorization.authorization.user.is_human_session();

    // This instance's lease has expired: it is about to exit, and others may
    // take it for dead and delete the rows of any socket it takes. The client
    // retries and lands on a healthy instance.
    if !ctx.connection_manager.is_accepting() {
        tracing::debug!("refusing a socket after this gateway's lease expired");
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }

    ws.on_upgrade(move |socket| {
        handle_websocket_connection(socket, ctx, config, macro_user_id, user_context, seen)
    })
    .into_response()
}

fn actor_kind(actor: UserOrInternalEntity<'_>) -> &'static str {
    match actor {
        UserOrInternalEntity::User(_) => "user",
        UserOrInternalEntity::Internal => "internal",
    }
}

/// Handles a new websocket connection
/// Should create a new connection in the connection manager,
/// and spawn tasks for both forwarding of messages, and reading incoming messages from the client.
/// If any part of forwarding or reading fails, then the connection should be removed from the connection manager.
///
/// The span names the socket by its connection id, not its user: a user id is
/// an email, and an error report made in this span captures its fields.
#[tracing::instrument(
    skip(socket, ctx, config, macro_user_id, user_context),
    fields(connection.id = tracing::field::Empty)
)]
async fn handle_websocket_connection(
    socket: WebSocket,
    ctx: ApiContext,
    config: Arc<Config>,
    macro_user_id: MacroUserIdStr<'static>,
    user_context: UserContext,
    seen: bool,
) {
    let (sink, stream) = socket.split();
    let (sender, receiver) = tokio::sync::mpsc::channel::<OutgoingMessage>(100);
    let connection_id = uuid::Uuid::new_v4().to_string();
    tracing::Span::current().record("connection.id", connection_id.as_str());

    // Create guard that records last online time when websocket connection closes
    let last_online_guard = ctx.last_online_worker.new_guard(macro_user_id.clone());

    let sender_connection_id = connection_id.clone();
    let sender_task = tokio::spawn(forwarder(sink, receiver, sender_connection_id));

    match ctx
        .connection_manager
        .add_connection(
            EntityType::User
                .with_entity_str(macro_user_id.as_ref())
                .with_connection_str(&connection_id)
                .with_user_str(macro_user_id.as_ref()),
            sender.clone(),
            sender_task.abort_handle(),
        )
        .await
    {
        Ok(()) => {}
        Err(AddConnectionError::LeaseExpired) => {
            tracing::debug!("refused a socket after this gateway's lease expired");
            return;
        }
        Err(AddConnectionError::Persistence(err)) => {
            tracing::error!(error=?err, "unable to add initial connection entry");
            return;
        }
    }

    let connection_context = ConnectionContext {
        api_context: &ctx,
        config: &config,
        user_context: &user_context,
        connection_id: &connection_id,
    };

    crate::service::fanout::connected(&connection_context, &macro_user_id).await;

    let grants = EntityGrants::new(
        macro_user_id.clone(),
        user_context.organization_id.map(i64::from),
    );
    let receiver_task =
        handle_websocket_stream(connection_context, stream, sender.clone(), grants).fuse();
    // Marked here, before the `select!` below can end on a socket that is
    // already closed; the future marks again every hour while it stays open.
    let marking = seen.then(|| ctx.seen_recorder.mark_while_open(macro_user_id.clone()));
    let mark_seen = async {
        match marking {
            Some(marking) => marking.await,
            None => std::future::pending::<()>().await,
        }
    };

    tokio::select! {
        res = sender_task => match res {
            Ok(_) => tracing::debug!("sender task finished"),
            // Dropping a connection aborts its forwarder: a refused send, or
            // an instance letting its sockets go.
            Err(err) if err.is_cancelled() => tracing::debug!("sender task aborted"),
            Err(err) => tracing::error!(error=?err, "sender task failed"),
        },
        res = receiver_task => {
            res.inspect(|_| tracing::debug!("receiver task finished"))
                .inspect_err(|err| {
                    tracing::error!(error=?err, "receiver task failed");
                }).ok();
        }
        () = mark_seen => {}
    }

    ctx.connection_manager
        .remove_connection(&connection_id.clone())
        .await
        .inspect(|_| tracing::debug!("connections removed"))
        .inspect_err(|e| {
            tracing::error!(
                error=?e,
                connection_id=?connection_id,
                "failed to remove connection after websocket connection closed"
            );
        })
        .ok();

    // After remove_connection, so consumers never see "gone" while the
    // gateway can still route to the socket.
    crate::service::fanout::disconnected(&connection_context).await;
    drop(last_online_guard);
}

/// Forwards messages from a [Receiver] to a [SplitSink]
/// This is useful as [SplitSink] does not implement [Clone]
async fn forwarder(
    mut sink: SplitSink<WebSocket, AxumWebsocketMessage>,
    mut receiver: Receiver<OutgoingMessage>,
    connection_id: String,
) -> Result<()> {
    while let Some(mut message) = receiver.recv().await {
        let queue_depth = receiver.len();
        let queue_max_capacity = receiver.max_capacity();
        let span = match &message {
            OutgoingMessage::Message(message) => {
                let span = tracing::info_span!(
                    "connection_gateway.websocket_send",
                    otel.kind = "producer",
                    message_type = %message.message_type,
                    connection.id = %connection_id,
                    connection.queue.observed_depth = queue_depth,
                    connection.queue.max_capacity = queue_max_capacity,
                    websocket.write_ms = tracing::field::Empty,
                    otel.status_code = tracing::field::Empty,
                    otel.status_description = tracing::field::Empty,
                );
                if let Some(parent) = message.remote_trace_context() {
                    let _ = span.set_parent(parent);
                }
                span
            }
            OutgoingMessage::Pong | OutgoingMessage::Binary(_) => tracing::Span::none(),
        };
        if let OutgoingMessage::Message(message) = &mut message {
            message.trace.clear();
        }

        if let Ok(msg) = message.try_into() {
            let write_span = span.clone();
            let result = async {
                let started = tokio::time::Instant::now();
                let mut send = std::pin::pin!(sink.send(msg));
                let result = tokio::select! {
                    result = &mut send => result,
                    () = tokio::time::sleep(SLOW_WEBSOCKET_OPERATION_THRESHOLD) => {
                        tracing::warn!(
                            connection.id = %connection_id,
                            connection.queue.observed_depth = receiver.len(),
                            connection.queue.max_capacity = queue_max_capacity,
                            "websocket write is blocked"
                        );
                        send.await
                    }
                };
                (result, started.elapsed())
            }
            .instrument(write_span)
            .await;
            let (result, write) = result;
            span.record("websocket.write_ms", write.as_millis() as u64);
            if let Err(err) = result {
                record_span_error(&span, &err);
                tracing::warn!(
                    error=?err,
                    "Failed to send message to WebSocket, client likely disconnected"
                );
                break;
            }
        }
    }

    Ok(())
}
