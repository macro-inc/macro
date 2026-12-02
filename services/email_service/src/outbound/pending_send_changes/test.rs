use axum::{Json, Router, extract::Path, routing::post};
use serde_json::{Value, json};

use super::*;

#[tokio::test]
async fn sends_empty_invalidation_to_only_the_attempt_owner() -> anyhow::Result<()> {
    let app =
        Router::new().route(
            "/message/send/{entity_type}/{entity_id}",
            post(
                |Path((entity_type, entity_id)): Path<(String, String)>,
                 Json(body): Json<Value>| async move {
                    assert_eq!(entity_type, "user");
                    assert_eq!(entity_id, "macro|sender@example.test");
                    assert_eq!(body, json!({ "message_type": CHANNEL, "message": {} }));
                    Json(json!({ "receipts": [] }))
                },
            ),
        );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", socket.local_addr()?);
    let server = tokio::spawn(async move { axum::serve(socket, app).await });
    let gateway = ConnectionGatewayClient::new("test-key".into(), url);
    let owner = MacroUserIdStr::parse_from_str("macro|sender@example.test")?;

    send_change(&gateway, owner).await?;
    server.abort();
    Ok(())
}
