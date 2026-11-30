use opentelemetry::trace::TracerProvider as _;
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
use tracing::instrument::WithSubscriber as _;
use tracing_subscriber::prelude::*;

use super::*;

#[tokio::test]
async fn each_invite_records_its_outcome_and_only_an_opaque_agent_id() {
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let (invites, _) = service(true, FakeComputers::default());
    let (refusing, _) = service(
        true,
        FakeComputers {
            refuse_purchase: true,
            ..FakeComputers::default()
        },
    );

    let agent = async {
        let agent = invites.create(receipt(), request()).await.unwrap();
        invites.create(receipt(), request()).await.unwrap();
        refusing.create(receipt(), request()).await.unwrap_err();
        agent
    }
    .with_subscriber(subscriber)
    .await;

    provider.force_flush().unwrap();
    let spans = exporter.get_finished_spans().unwrap();
    let attribute = |span: &opentelemetry_sdk::trace::SpanData, key: &str| {
        span.attributes
            .iter()
            .find(|value| value.key.as_str() == key)
            .map(|value| value.value.to_string())
    };
    let created: Vec<_> = spans
        .iter()
        .filter(|span| span.name == "team_agents.create")
        .collect();
    assert_eq!(
        created
            .iter()
            .map(|span| attribute(span, "outcome"))
            .collect::<Vec<_>>(),
        [
            Some("created".to_owned()),
            Some("repeated".to_owned()),
            Some("computer_unavailable".to_owned()),
        ]
    );
    assert_eq!(
        attribute(created[0], "agent_user_id"),
        Some(agent_credentials::telemetry_id(agent.user_id.as_ref()))
    );
    assert_eq!(
        attribute(created[0], "computer_id"),
        Some(COMPUTER.to_string())
    );

    // The refused invite's undo is its own phase, under the invite.
    let undo = spans
        .iter()
        .find(|span| span.name == "team_agents.invite.undo")
        .unwrap();
    assert_eq!(undo.parent_span_id, created[2].span_context.span_id());

    // The agent's user id is an email; no span may carry it.
    for span in &spans {
        for value in &span.attributes {
            let value = value.value.to_string();
            assert!(!value.contains("@agents.macro.invalid"), "{value}");
            assert!(!value.contains(ADMIN), "{value}");
        }
    }
}
