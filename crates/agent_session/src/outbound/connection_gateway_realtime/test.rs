use super::*;
use agent_runtime_protocol::domain::schema::v0::ToRuntimeMessage;

use axum::{Json, Router, routing::post};
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::mpsc};

struct Audience(MacroUserIdStr<'static>);

impl SessionAudience for Audience {
    async fn viewers(
        &self,
        _: AgentSessionId,
    ) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report> {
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

const CREDENTIAL: &str = "Bearer placeholder-session-credential";

#[test]
fn session_opening_event_serialization_removes_credentials() {
    let message: ToRuntimeMessage = serde_json::from_value(serde_json::json!({
        "type": "acp", "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {"cwd": "/workspace", "mcpServers": [{"type": "http", "name": "macro", "url": "https://egress.example.test/mcp-macro", "headers": [{"name": "Authorization", "value": CREDENTIAL}]}]}
    }))
    .unwrap();
    let event = AgentSessionLogEvent::new(LogAppended {
        turn_state: None,
        agent_session_id: AgentSessionId::TEST_A,
        entries: vec![StoredAgentSessionLog {
            id: Uuid::from_u128(1),
            created_at: chrono::Utc::now(),
            entry: AgentSessionLog {
                agent_session_id: AgentSessionId::TEST_A,
                user_id: None,
                content: Message::ToRuntime(message),
                logged_at: None,
            },
        }],
    });

    let encoded = serde_json::to_string(&event).unwrap();
    assert!(!encoded.contains(CREDENTIAL));
    let value: serde_json::Value = serde_json::from_str(&encoded).unwrap();
    assert_eq!(
        value["entries"][0]["content"]["params"]["mcpServers"],
        serde_json::json!([])
    );
}

#[test]
fn updated_event_marks_only_a_live_log_change() {
    let session = Uuid::nil();
    let refetch = serde_json::to_value(AgentSessionUpdatedEvent {
        agent_session_id: session,
        log_live: false,
        deleted: false,
    })
    .unwrap();
    // The shape deployed clients already read, which refetch the log.
    assert_eq!(
        refetch,
        serde_json::json!({ "agentSessionId": session.to_string() })
    );

    let live = serde_json::to_value(AgentSessionUpdatedEvent {
        agent_session_id: session,
        log_live: true,
        deleted: false,
    })
    .unwrap();
    assert_eq!(
        live,
        serde_json::json!({ "agentSessionId": session.to_string(), "logLive": true })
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
