use super::*;
use crate::domain::audience::SessionAudience;
use axum::{Json, Router, routing::post};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::mpsc};

struct Audience(MacroUserIdStr<'static>);

impl SessionAudience for Audience {
    async fn viewers(&self, _: AgentSessionId) -> Result<SessionViewers, rootcause::Report> {
        Ok(vec![self.0.clone()])
    }
}

async fn gateway(response: Value) -> (Arc<ConnectionGatewayClient>, mpsc::Receiver<Value>) {
    let (requests, received) = mpsc::channel(4);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new().route(
        "/message/batch_send",
        post(move |Json(body): Json<Value>| async move {
            requests.send(body).await.unwrap();
            Json(response)
        }),
    );
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = Arc::new(ConnectionGatewayClient::new(
        "test".to_owned(),
        format!("http://{address}"),
    ));
    (client, received)
}

#[tokio::test]
async fn session_signal_survives_gateway_delivery_failure() {
    let viewer = MacroUserIdStr::try_from_email("viewer@example.com").unwrap();
    let (client, mut requests) = gateway(json!({})).await;
    let gateway = ConnectionGatewayAgentSessionRealtime::new(client, Audience(viewer.clone()));
    let session = AgentSessionId::new();

    let updated = gateway.publish_updated(session).await;
    let renamed = gateway
        .publish_renamed(AgentSessionRenamed {
            agent_session_id: session,
            name: "Example".to_owned(),
        })
        .await;
    assert_eq!(updated.unwrap(), [viewer.clone()]);
    assert_eq!(renamed.unwrap(), [viewer]);
    assert_eq!(
        requests.recv().await.unwrap()["message_type"],
        "agent_session_updated"
    );
    assert_eq!(
        requests.recv().await.unwrap()["message_type"],
        AGENT_SESSION_RENAMED
    );
}

#[tokio::test]
async fn session_signal_refreshes_gateway_clients_after_deletion() {
    let viewer = MacroUserIdStr::try_from_email("viewer@example.com").unwrap();
    let (client, mut requests) = gateway(json!({"receipts": []})).await;
    let gateway = ConnectionGatewayAgentSessionRealtime::new(client, Audience(viewer.clone()));
    let session = AgentSessionId::new();

    gateway
        .publish_deleted(session, vec![viewer])
        .await
        .unwrap();

    let sent = requests.try_recv().expect("gateway received deletion");
    assert_eq!(sent["message_type"], "agent_session_updated");
    assert_eq!(sent["message"]["agentSessionId"], session.to_string());
    assert_eq!(sent["message"]["deleted"], true);
}
