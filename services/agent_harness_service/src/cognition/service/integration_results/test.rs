use super::*;
use connectors::{ConnectorId, ConnectorKey, ServerUrl};
use macro_event_broker::{EventBrokerError, MacroEvent};
use macro_user_id::{cowlike::CowLike as _, user_id::MacroUserIdStr};
use std::sync::Mutex;

#[derive(Clone, Default)]
struct RecordingBroker {
    published: Arc<Mutex<Vec<(String, String, serde_json::Value)>>>,
    refuse: bool,
}

impl MacroEventBroker for RecordingBroker {
    fn send_event<E: MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<tokio::task::JoinHandle<Result<(), EventBrokerError>>, EventBrokerError> {
        if self.refuse {
            return Err(EventBrokerError::Publish("broker refused".to_string()));
        }
        self.published.lock().unwrap().push((
            event.topic().to_owned(),
            event.key().to_owned(),
            serde_json::to_value(event.event())?,
        ));
        Ok(tokio::spawn(async { Ok(()) }))
    }
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned()
}

/// The published envelope without its random `event_id`.
fn without_event_id(mut envelope: serde_json::Value) -> serde_json::Value {
    let event_id = envelope.as_object_mut().unwrap().remove("event_id");
    assert!(event_id.is_some());
    envelope
}

#[tokio::test]
async fn a_connected_app_is_published_keyed_by_its_user() {
    let broker = RecordingBroker::default();
    let hook = IntegrationResults::new(broker.clone()).hook();

    hook(ConnectResult {
        user: owner(),
        key: ConnectorKey::App(ConnectorId::parse("slack_v2").unwrap()),
        outcome: ConnectOutcome::Connected,
        reason: None,
    })
    .await;

    let published = broker.published.lock().unwrap().clone();
    let [(topic, key, envelope)] = published.as_slice() else {
        panic!("expected one event, got {published:?}");
    };
    assert_eq!(topic, "macro.integrations");
    assert_eq!(key, "macro|owner@example.com");
    assert_eq!(
        without_event_id(envelope.clone()),
        serde_json::json!({
            "schema_version": 1,
            "event_type": "integration.connect_finished",
            "metadata": {
                "userId": "macro|owner@example.com",
                "connectorKey": "app/slack",
                "outcome": "connected"
            }
        })
    );
}

#[tokio::test]
async fn a_rejected_server_sign_in_carries_its_reason() {
    let broker = RecordingBroker::default();
    let results = IntegrationResults::new(broker.clone());
    let server = ConnectorKey::Server(ServerUrl::parse("https://mcp.example.com/mcp").unwrap());

    results.publish(ConnectResult {
        user: owner(),
        key: server.clone(),
        outcome: ConnectOutcome::Rejected,
        reason: Some("access_denied".to_owned()),
    });

    let published = broker.published.lock().unwrap().clone();
    assert_eq!(
        without_event_id(published[0].2.clone()),
        serde_json::json!({
            "schema_version": 1,
            "event_type": "integration.connect_finished",
            "metadata": {
                "userId": "macro|owner@example.com",
                "connectorKey": key_string(&server),
                "outcome": "rejected",
                "reason": "access_denied"
            }
        })
    );
}

#[tokio::test]
async fn a_broker_that_refuses_the_event_does_not_fail_the_connect() {
    let results = IntegrationResults::new(RecordingBroker {
        refuse: true,
        ..RecordingBroker::default()
    });

    results.publish(ConnectResult {
        user: owner(),
        key: ConnectorKey::App(ConnectorId::parse("linear").unwrap()),
        outcome: ConnectOutcome::Failed,
        reason: Some("not_recorded".to_owned()),
    });
}
