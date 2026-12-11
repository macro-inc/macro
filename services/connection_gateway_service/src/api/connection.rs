use crate::{
    config::Config,
    constants::SLOW_WEBSOCKET_OPERATION_THRESHOLD,
    context::{ApiContext, AppState, AuthorizationService},
    model::{
        connection::ConnectionContext,
        message::{OutgoingMessage, record_span_error},
        tracking::EntityConnectionExt,
    },
    service::entity_grants::EntityGrants,
};
use anyhow::Result;
use axum::http::HeaderMap;
use axum::{
    Router,
    extract::{
        State,
        ws::{Message as AxumWebsocketMessage, WebSocket, WebSocketUpgrade},
    },
    response::IntoResponse,
    routing::get,
};
use entity_kind::EntityType;
use futures::{
    FutureExt,
    sink::SinkExt,
    stream::{SplitSink, StreamExt},
};
use macro_user_id::user_id::MacroUserIdStr;
use messages::handle_websocket_stream;
use shared_types::user::UserContext;
use std::sync::Arc;
use tokio::sync::mpsc::Receiver;
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::UserOrInternal,
};

mod messages;
#[cfg(test)]
mod revocation_test;

/// How often a socket opened with an account manager's key re-runs that key,
/// so revoking the grant closes the socket within this long.
const MANAGER_RECHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(ws_handler))
}

/// Handle upgrading the https connection to a websocket connection
#[tracing::instrument(
    skip(ws, authorization, headers, authorization_state, ctx, config),
    fields(actor = %authorization.acting_entity())
)]
pub async fn ws_handler(
    ws: WebSocketUpgrade,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    headers: HeaderMap,
    State(authorization_state): State<MacroAuthorizationState<AuthorizationService>>,
    State(ctx): State<ApiContext>,
    State(config): State<Arc<Config>>,
) -> impl IntoResponse {
    let macro_user_id = authorization.authorization.user.macro_user_id.clone();
    let user_context = authorization.authorization.user.user_context.clone();
    // Only the person's own client counts as them being around, not an API
    // token, an agent or an internal service connecting for them.
    let seen = authorization.authorization.user.is_human_session();
    // A manager's socket must not outlast its grant: it re-runs the key on
    // an interval and closes once the key no longer authenticates as this
    // account. Other credentials stay as they were.
    let revocation: Option<RecheckCredential> = authorization
        .authorization
        .user
        .account_manager()
        .is_some()
        .then(|| RecheckCredential {
            headers,
            user: macro_user_id.as_ref().to_owned(),
            authorization_state,
        });

    let guard = ctx.connection_manager.socket_guard();
    ws.on_upgrade(move |socket| async move {
        handle_websocket_connection(
            socket,
            ctx,
            config,
            macro_user_id,
            user_context,
            seen,
            revocation,
        )
        .await;
        drop(guard);
    })
}

/// Re-runs a socket's credential on the headers it opened with.
struct RecheckCredential {
    headers: HeaderMap,
    user: String,
    authorization_state: MacroAuthorizationState<AuthorizationService>,
}

impl RecheckCredential {
    /// `Some(false)` once the credential is refused or acts as someone else,
    /// `None` when the check itself failed (the socket stays open).
    async fn still_valid(&self) -> Option<bool> {
        use axum::extract::FromRequestParts as _;
        let mut request = axum::http::Request::new(());
        *request.headers_mut() = self.headers.clone();
        let (mut parts, ()) = request.into_parts();
        match MacroAuthorizationExtractor::<AuthorizationService, UserOrInternal>::from_request_parts(
            &mut parts,
            &self.authorization_state,
        )
        .await
        {
            Ok(authorized) => Some(authorized.authorization.user.macro_user_id.as_ref() == self.user),
            Err(rejection) if rejection.status.is_server_error() => None,
            Err(_) => Some(false),
        }
    }
}

/// Resolves once `still_valid` answers `Some(false)`, checking every
/// `interval`; a check that fails (`None`) keeps waiting.
async fn until_revoked<F, Fut>(mut still_valid: F, interval: std::time::Duration)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<bool>>,
{
    let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + interval, interval);
    loop {
        ticks.tick().await;
        match still_valid().await {
            Some(false) => return,
            Some(true) => {}
            None => {
                tracing::warn!("re-checking a manager's socket credential failed; keeping it open")
            }
        }
    }
}

/// Handles a new websocket connection
/// Should create a new connection in the connection manager,
/// and spawn tasks for both forwarding of messages, and reading incoming messages from the client.
/// If any part of forwarding or reading fails, then the connection should be removed from the connection manager.
#[tracing::instrument(skip(socket, ctx, config, macro_user_id, user_context, revocation), fields(user_id=?macro_user_id))]
async fn handle_websocket_connection(
    socket: WebSocket,
    ctx: ApiContext,
    config: Arc<Config>,
    macro_user_id: MacroUserIdStr<'static>,
    user_context: UserContext,
    seen: bool,
    revocation: Option<RecheckCredential>,
) {
    let (sink, stream) = socket.split();
    let (sender, receiver) = tokio::sync::mpsc::channel::<OutgoingMessage>(100);
    let connection_id = uuid::Uuid::new_v4().to_string();

    // Create guard that records last online time when websocket connection closes
    let last_online_guard = ctx.last_online_worker.new_guard(macro_user_id.clone());

    let sender_connection_id = connection_id.clone();
    let sender_task = tokio::spawn(forwarder(sink, receiver, sender_connection_id));

    if let Err(err) = ctx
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
        tracing::error!(error=?err, "unable to add initial connection entry");
        return;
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

    let revoked = async {
        match &revocation {
            Some(credential) => {
                until_revoked(|| credential.still_valid(), MANAGER_RECHECK_INTERVAL).await;
            }
            None => std::future::pending::<()>().await,
        }
    };

    tokio::select! {
        res = sender_task => {
            res.inspect(|_| tracing::debug!("sender task finished"))
                .inspect_err(|err| {
                    tracing::error!(error=?err, "sender task failed");
                }).ok();
        }
        res = receiver_task => {
            res.inspect(|_| tracing::debug!("receiver task finished"))
                .inspect_err(|err| {
                    tracing::error!(error=?err, "receiver task failed");
                }).ok();
        }
        () = mark_seen => {}
        () = revoked => {
            tracing::info!("closing the socket: its account manager grant was revoked");
        }
        // The instance is stopping: clean up below as on a client close, so
        // the deploy leaves no entries behind.
        () = ctx.connection_manager.draining() => {
            tracing::debug!("closing the socket: instance is stopping");
        }
    }

    ctx.connection_manager
        .remove_connection(&connection_id.clone())
        .await
        .inspect(|_| tracing::debug!("connections removed"))
        .inspect_err(|e| {
            tracing::error!(
                error=?e,
                connection_id=?connection_id,
                user_id=?user_context.user_id,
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
