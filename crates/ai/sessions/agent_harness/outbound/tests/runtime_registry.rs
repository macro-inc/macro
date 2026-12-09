use agent_client_protocol::schema::v1::SessionId;
use agent_harness_core::{
    model::{ListedSessions, RuntimeAccessFacts},
    ports::{HarnessBindings, RuntimeConnections},
    runtime_registry::{HarnessKeyedConnections, RuntimeRegistry},
};
use agent_runtime_protocol_core::schema::v0::{ToRuntimeMessage, ToServerMessage};
use agent_session_core::model::AgentSessionId;
use bot_id::BotId;
use harness_id::HarnessId;
use macro_user_id::user_id::MacroUserIdStr;
use std::{sync::Arc, time::Duration};

struct Binding;

impl HarnessBindings for Binding {
    async fn harness_for(&self, bot: BotId) -> anyhow::Result<Option<HarnessId>> {
        Ok((bot == BotId::TEST_A).then_some(HarnessId::TEST_A))
    }

    async fn access_facts(
        &self,
        _: BotId,
        _: Option<&MacroUserIdStr<'static>>,
    ) -> anyhow::Result<Option<RuntimeAccessFacts>> {
        Ok(None)
    }

    async fn sessions_on_harness(
        &self,
        _: HarnessId,
        _: &[SessionId],
    ) -> anyhow::Result<ListedSessions> {
        Ok(ListedSessions::default())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redial_closes_the_displaced_socket_while_a_session_still_holds_it() {
    use agent_runtime_protocol_core::channel::Channel;
    use agent_runtime_protocol_outbound::websocket::ServerTransport;
    use futures::StreamExt;
    use tokio_tungstenite::tungstenite::Message;

    let transport: Arc<ServerTransport<ToRuntimeMessage, ToServerMessage>> =
        Arc::new(ServerTransport::new());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = Arc::clone(&transport).into_router();
    let server = tokio::spawn(async move { axum::serve(listener, app).await });
    let (mut displaced_runtime, _) = tokio_tungstenite::connect_async(format!("ws://{address}"))
        .await
        .expect("the runtime dials");
    let accepted = transport.accept().await.expect("the dial is accepted");

    let registry = RuntimeRegistry::new();
    registry.attach(HarnessId::TEST_A, accepted);
    let bound = HarnessKeyedConnections::new(Binding, Arc::clone(&registry));
    let _session = bound
        .bind(BotId::TEST_A, AgentSessionId::new())
        .await
        .expect("the first dial is bindable");

    let (redial, _redialed_runtime) = Channel::<ToRuntimeMessage, ToServerMessage>::duplex();
    registry.attach(HarnessId::TEST_A, redial);

    // The session still holds the displaced connection's sender, which used
    // to keep its socket open - and pinging - until the runtime next spoke.
    let closed = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match displaced_runtime.next().await {
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(
        closed.is_ok(),
        "the displaced runtime should see its socket close so it knows to redial"
    );
    server.abort();
}
