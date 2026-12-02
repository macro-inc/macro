//! Verify privacy at the domain and HTTP adapter's channel-message spans.
#![cfg(feature = "outbound")]

use std::sync::{Arc, Mutex};

use connection::domain::{ports::ConnectionService as _, service::ConnectionServiceImpl};
use connection::outbound::connection_gateway_client::ConnectionGatewayImpl;
use connection_gateway_client::client::ConnectionGatewayClient;
use entity_access::domain::ports::NoOpEntityAccessService;
use macro_user_id::user_id::MacroUserIdStr;
use tracing::{Subscriber, instrument::WithSubscriber, span::Attributes};
use tracing_subscriber::{Layer, layer::Context, prelude::*};

struct RecipientSpans(Arc<Mutex<Vec<&'static str>>>);

impl<S: Subscriber> Layer<S> for RecipientSpans {
    fn on_new_span(&self, attrs: &Attributes<'_>, _: &tracing::Id, _: Context<'_, S>) {
        let metadata = attrs.metadata();
        if matches!(
            metadata.name(),
            "send_channel_message" | "batch_send_message"
        ) {
            assert!(metadata.fields().field("users").is_none());
            assert!(metadata.fields().field("recipient_count").is_some());
            self.0.lock().unwrap().push(metadata.name());
        }
    }
}

#[tokio::test]
async fn channel_message_spans_expose_counts_without_recipient_ids() -> anyhow::Result<()> {
    let spans = Arc::new(Mutex::new(Vec::new()));
    let subscriber = tracing_subscriber::registry().with(RecipientSpans(spans.clone()));
    // A malformed URL exercises both spans without contacting a service.
    let gateway = ConnectionGatewayImpl::new(ConnectionGatewayClient::new(
        "test-key".into(),
        "invalid-url".into(),
    ));
    let service = ConnectionServiceImpl::new(Arc::new(NoOpEntityAccessService), Arc::new(gateway));
    let user = MacroUserIdStr::parse_from_str("macro|recipient@example.test")?;
    let _ = service
        .send_channel_message(&[user], "call_participant_joined", serde_json::json!({}))
        .with_subscriber(subscriber)
        .await;

    assert_eq!(
        *spans.lock().unwrap(),
        ["send_channel_message", "batch_send_message"]
    );
    Ok(())
}
