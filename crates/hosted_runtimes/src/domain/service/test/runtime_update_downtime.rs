//! The agent's online report after a runtime update's restart ends that
//! update's downtime.

use super::*;
use crate::domain::fakes::StoredRuntimeUpdate;
use crate::domain::runtime_update::{
    RuntimeBundle, RuntimeUpdateDowntime, RuntimeUpdateKind, RuntimeUpdateOutcome,
};
use opentelemetry::trace::TracerProvider;
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
use tracing_subscriber::prelude::*;

const COMPUTER: ComputerId = ComputerId::new_from_uuid(Uuid::from_u128(1));
const OLDER: Uuid = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0001);
const NEWER: Uuid = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0002);
const FROM: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const TO: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn bundle() -> RuntimeBundle {
    RuntimeBundle {
        version: TO.to_owned(),
        digest: "c".repeat(64),
        url: format!(
            "https://fixture.s3.amazonaws.com/agent-runtime-bundles/{TO}/runtime.tar.zst?X-Amz-Signature=fixture"
        ),
        kind: RuntimeUpdateKind::Update,
    }
}

fn running_agent_computer() -> FakeRepo {
    let repo = FakeRepo::default();
    repo.computers.lock().unwrap().insert(
        COMPUTER,
        computer(
            COMPUTER,
            Phase::Running,
            BillingState::Active {
                subscription_item: item("si_1"),
            },
        ),
    );
    repo
}

#[tokio::test]
async fn the_first_online_report_after_the_restart_stamps_the_newest_update() {
    let repo = running_agent_computer();
    let mut finished = StoredRuntimeUpdate::pending(OLDER, COMPUTER, bundle());
    finished.outcome = Some(RuntimeUpdateOutcome::Applied);
    finished.restarted_at = Some(now() - chrono::Duration::days(1));
    let mut pending = StoredRuntimeUpdate::pending(NEWER, COMPUTER, bundle());
    pending.from_version = Some(FROM.to_owned());
    pending.fenced_at = Some(now() - chrono::Duration::seconds(12));
    pending.restarted_at = Some(now() - chrono::Duration::seconds(5));
    *repo.runtime_updates.lock().unwrap() = vec![finished, pending];
    let service = service_with(repo, FakeBilling::default());
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));

    {
        let _default = tracing::subscriber::set_default(subscriber);
        service.agent_online(TEAM, COMPUTER).await.unwrap();
    }

    let updates = service.repo.runtime_updates.lock().unwrap().clone();
    assert_eq!(updates[0].back_online_at, None);
    assert_eq!(updates[1].back_online_at, Some(now()));
    drop(updates);
    provider.force_flush().unwrap();
    let spans = exporter.get_finished_spans().unwrap();
    let back_online = spans
        .iter()
        .find(|span| span.name == "computer.runtime_update.back_online")
        .unwrap();
    let field = |key: &str| {
        back_online
            .attributes
            .iter()
            .find(|attribute| attribute.key.as_str() == key)
            .map(|attribute| attribute.value.to_string())
    };
    assert_eq!(field("computer_id"), Some(COMPUTER.to_string()));
    assert_eq!(field("update_id"), Some(NEWER.to_string()));
    assert_eq!(field("from_version").as_deref(), Some(FROM));
    assert_eq!(field("to_version").as_deref(), Some(TO));
    assert_eq!(field("outcome"), None);
    assert_eq!(field("unavailable_ms").as_deref(), Some("12000"));
    assert_eq!(field("offline_ms").as_deref(), Some("5000"));
    // A second report changes nothing.
    assert_eq!(
        service
            .repo
            .runtime_update_back_online(COMPUTER, now())
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn an_update_that_has_not_restarted_the_agent_is_not_stamped() {
    let repo = running_agent_computer();
    let mut draining = StoredRuntimeUpdate::pending(NEWER, COMPUTER, bundle());
    draining.fenced_at = Some(now() - chrono::Duration::seconds(3));
    *repo.runtime_updates.lock().unwrap() = vec![draining];
    let service = service_with(repo, FakeBilling::default());

    service.agent_online(TEAM, COMPUTER).await.unwrap();

    assert_eq!(
        service.repo.runtime_updates.lock().unwrap()[0].back_online_at,
        None
    );
}

#[tokio::test]
async fn an_older_update_never_pairs_with_a_later_online_report() {
    let repo = running_agent_computer();
    let mut older = StoredRuntimeUpdate::pending(OLDER, COMPUTER, bundle());
    older.outcome = Some(RuntimeUpdateOutcome::RolledBack);
    older.restarted_at = Some(now() - chrono::Duration::hours(2));
    let mut refused = StoredRuntimeUpdate::pending(NEWER, COMPUTER, bundle());
    refused.outcome = Some(RuntimeUpdateOutcome::Refused);
    *repo.runtime_updates.lock().unwrap() = vec![older, refused];
    let service = service_with(repo, FakeBilling::default());

    service.agent_online(TEAM, COMPUTER).await.unwrap();

    let updates = service.repo.runtime_updates.lock().unwrap().clone();
    assert_eq!(updates[0].back_online_at, None);
    assert_eq!(updates[1].back_online_at, None);
}

#[tokio::test]
async fn a_stamp_that_cannot_be_written_does_not_fail_the_online_report() {
    let repo = running_agent_computer();
    let mut pending = StoredRuntimeUpdate::pending(NEWER, COMPUTER, bundle());
    pending.restarted_at = Some(now() - chrono::Duration::seconds(5));
    *repo.runtime_updates.lock().unwrap() = vec![pending];
    repo.fail_runtime_update_stamps
        .store(true, Ordering::SeqCst);
    let service = service_with(repo, FakeBilling::default());

    service.agent_online(TEAM, COMPUTER).await.unwrap();

    assert_eq!(
        service.repo.computers.lock().unwrap()[&COMPUTER].setup_completed_at,
        Some(now())
    );
    assert_eq!(
        service.repo.runtime_updates.lock().unwrap()[0].back_online_at,
        None
    );
}

#[test]
fn downtime_runs_from_the_fence_and_from_the_restart_to_the_online_report() {
    let downtime = RuntimeUpdateDowntime {
        id: NEWER,
        to_version: TO.to_owned(),
        from_version: Some(FROM.to_owned()),
        outcome: None,
        fenced_at: Some(now() - chrono::Duration::milliseconds(12_500)),
        restarted_at: now() - chrono::Duration::milliseconds(4_250),
        back_online_at: now(),
    };

    assert_eq!(
        downtime.unavailable(),
        Some(chrono::Duration::milliseconds(12_500))
    );
    assert_eq!(downtime.offline(), chrono::Duration::milliseconds(4_250));
    assert_eq!(
        RuntimeUpdateDowntime {
            fenced_at: None,
            ..downtime
        }
        .unavailable(),
        None
    );
}
