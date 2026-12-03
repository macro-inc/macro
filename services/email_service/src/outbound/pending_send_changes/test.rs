use axum::{Json, Router, routing::post};
use serde_json::{Value, json};

use super::*;

#[tokio::test]
async fn sends_empty_invalidation_to_only_the_literal_attempt_owner() -> anyhow::Result<()> {
    let app = Router::new().route(
        "/message/batch_send",
        post(|Json(body): Json<Value>| async move {
            assert_eq!(
                body,
                json!({
                    "message_type": CHANNEL,
                    "message": {},
                    "entities": [{
                        "entity_type": "user",
                        "entity_id": "macro|send%65r@example.test",
                    }],
                })
            );
            Json(json!({ "receipts": [] }))
        }),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", socket.local_addr()?);
    let server = tokio::spawn(async move { axum::serve(socket, app).await });
    let gateway = ConnectionGatewayClient::new("test-key".into(), url);
    let owner = MacroUserIdStr::parse_from_str("macro|send%65r@example.test")?;

    send_change(&gateway, owner).await?;
    server.abort();
    Ok(())
}
