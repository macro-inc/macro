use super::*;
use opentelemetry::trace::TracerProvider;
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SpanData};
use tracing_subscriber::prelude::*;

const COMPUTER: ComputerId = ComputerId::new_from_uuid(Uuid::from_u128(0x0c));
const UPDATE: Uuid = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0001);
const FROM: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// Read `output` as the guest's stdout under a guest span, and return what
/// was kept, the progress sent and every finished span.
async fn read(output: &str) -> (GuestOutput, Vec<RuntimeUpdateProgress>, Vec<SpanData>) {
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let (progress, mut sent) = tokio::sync::mpsc::unbounded_channel();
    let kept = {
        let _default = tracing::subscriber::set_default(subscriber);
        let guest = tracing::info_span!(
            "computer.runtime_update.guest",
            from_version = tracing::field::Empty,
            reason = tracing::field::Empty
        );
        let mut phases = RuntimePhases {
            guest: guest.clone(),
            computer: COMPUTER,
            update: UPDATE,
            open: None,
        };
        let kept = read_guest_output(output.as_bytes(), &mut phases, &progress)
            .await
            .unwrap();
        drop(phases);
        drop(guest);
        kept
    };
    drop(progress);
    let mut steps = Vec::new();
    while let Some(step) = sent.recv().await {
        steps.push(step);
    }
    provider.force_flush().unwrap();
    (kept, steps, exporter.get_finished_spans().unwrap())
}

fn attribute(span: &SpanData, key: &str) -> Option<String> {
    span.attributes
        .iter()
        .find(|attribute| attribute.key.as_str() == key)
        .map(|attribute| attribute.value.to_string())
}

#[test]
fn guest_lines_parse_phases_and_the_replaced_runtime_only_in_their_exact_form() {
    assert_eq!(
        guest_line("macro-agent-runtime-phase=drain_wait:start"),
        GuestLine::PhaseStart(RuntimePhase::DrainWait)
    );
    assert_eq!(
        guest_line("macro-agent-runtime-phase=restart_ready:end"),
        GuestLine::PhaseEnd(RuntimePhase::RestartReady)
    );
    assert_eq!(
        guest_line("macro-agent-runtime-from=image"),
        GuestLine::From("image")
    );
    assert_eq!(
        guest_line("macro-agent-runtime-from=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        GuestLine::From(FROM)
    );
    assert_eq!(
        guest_line("macro-agent-runtime-phase=reboot:start"),
        GuestLine::Other
    );
    assert_eq!(
        guest_line("macro-agent-runtime-phase=switch:started"),
        GuestLine::Other
    );
    assert_eq!(
        guest_line("macro-agent-runtime-from=aaaa"),
        GuestLine::Other
    );
    assert_eq!(
        guest_line("macro-agent-runtime-from=imagex"),
        GuestLine::Other
    );
    assert_eq!(
        guest_line("restarting macro-agent.service"),
        GuestLine::Other
    );
    assert_eq!(guest_line("macro-agent-runtime-result=0"), GuestLine::Other);
    assert_eq!(
        guest_line("macro-agent-runtime-reason=active work did not drain"),
        GuestLine::Reason("active work did not drain")
    );
    assert_eq!(guest_line("macro-agent-runtime-reason="), GuestLine::Other);
}

#[tokio::test]
async fn an_applied_update_traces_every_phase_as_completed_and_reports_its_progress() {
    let (kept, steps, spans) = read(
        "macro-agent-runtime-from=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
macro-agent-runtime-phase=download:start
macro-agent-runtime-phase=download:end
macro-agent-runtime-phase=digest:start
macro-agent-runtime-phase=digest:end
macro-agent-runtime-phase=extract:start
macro-agent-runtime-phase=extract:end
macro-agent-runtime-phase=drain_wait:start
macro-agent-runtime-phase=drain_wait:end
macro-agent-runtime-phase=switch:start
macro-agent-runtime-phase=switch:end
restarting macro-agent.service with runtime bbbb
macro-agent-runtime-phase=restart_ready:start
macro-agent-runtime-phase=restart_ready:end
runtime bbbb is ready
macro-agent-runtime-result=0
",
    )
    .await;

    assert_eq!(
        kept,
        GuestOutput {
            last_line: Some("macro-agent-runtime-result=0".to_owned()),
            from_version: Some(FROM.to_owned()),
            reason: None,
        }
    );
    assert_eq!(
        steps,
        vec![
            RuntimeUpdateProgress::Replacing {
                from: FROM.to_owned()
            },
            RuntimeUpdateProgress::Fenced {},
            RuntimeUpdateProgress::Restarted {},
        ]
    );
    let guest = spans
        .iter()
        .find(|span| span.name == "computer.runtime_update.guest")
        .unwrap();
    assert_eq!(attribute(guest, "from_version").as_deref(), Some(FROM));
    let phases: Vec<_> = spans
        .iter()
        .filter(|span| span.name != "computer.runtime_update.guest")
        .map(|span| {
            assert_eq!(span.parent_span_id, guest.span_context.span_id());
            assert_eq!(attribute(span, "computer_id"), Some(COMPUTER.to_string()));
            assert_eq!(attribute(span, "update_id"), Some(UPDATE.to_string()));
            (span.name.to_string(), attribute(span, "completed"))
        })
        .collect();
    assert_eq!(
        phases,
        vec![
            (
                "computer.runtime_update.download".to_owned(),
                Some("true".to_owned())
            ),
            (
                "computer.runtime_update.digest".to_owned(),
                Some("true".to_owned())
            ),
            (
                "computer.runtime_update.extract".to_owned(),
                Some("true".to_owned())
            ),
            (
                "computer.runtime_update.drain_wait".to_owned(),
                Some("true".to_owned())
            ),
            (
                "computer.runtime_update.switch".to_owned(),
                Some("true".to_owned())
            ),
            (
                "computer.runtime_update.restart_ready".to_owned(),
                Some("true".to_owned())
            ),
        ]
    );
    assert!(matches!(
        terminal_outcome(kept.last_line.as_deref(), 0),
        Ok(RuntimeUpdateOutcome::Applied)
    ));
}

#[tokio::test]
async fn a_candidate_that_never_gets_ready_leaves_its_phase_incomplete_and_traces_the_rollback() {
    let (kept, steps, spans) = read(
        "macro-agent-runtime-from=image
macro-agent-runtime-phase=drain_wait:start
macro-agent-runtime-phase=drain_wait:end
macro-agent-runtime-phase=switch:start
macro-agent-runtime-phase=switch:end
macro-agent-runtime-phase=restart_ready:start
macro-agent-runtime-phase=rollback:start
restored runtime image
restored runtime image is ready
macro-agent-runtime-phase=rollback:end
macro-agent-runtime-result=2
",
    )
    .await;

    assert_eq!(
        steps,
        vec![
            RuntimeUpdateProgress::Replacing {
                from: "image".to_owned()
            },
            RuntimeUpdateProgress::Fenced {},
            RuntimeUpdateProgress::Restarted {},
        ]
    );
    let phases: Vec<_> = spans
        .iter()
        .filter(|span| span.name != "computer.runtime_update.guest")
        .map(|span| (span.name.to_string(), attribute(span, "completed")))
        .collect();
    assert_eq!(
        phases,
        vec![
            (
                "computer.runtime_update.drain_wait".to_owned(),
                Some("true".to_owned())
            ),
            (
                "computer.runtime_update.switch".to_owned(),
                Some("true".to_owned())
            ),
            (
                "computer.runtime_update.restart_ready".to_owned(),
                Some("false".to_owned())
            ),
            (
                "computer.runtime_update.rollback".to_owned(),
                Some("true".to_owned())
            ),
        ]
    );
    assert!(matches!(
        terminal_outcome(kept.last_line.as_deref(), 2),
        Ok(RuntimeUpdateOutcome::RolledBack)
    ));
}

#[tokio::test]
async fn output_that_ends_mid_phase_closes_it_incomplete_and_is_interrupted() {
    let (kept, steps, spans) = read(
        "macro-agent-runtime-from=image
macro-agent-runtime-phase=drain_wait:start
",
    )
    .await;

    assert_eq!(
        steps,
        vec![
            RuntimeUpdateProgress::Replacing {
                from: "image".to_owned()
            },
            RuntimeUpdateProgress::Fenced {},
        ]
    );
    let drain = spans
        .iter()
        .find(|span| span.name == "computer.runtime_update.drain_wait")
        .unwrap();
    assert_eq!(attribute(drain, "completed").as_deref(), Some("false"));
    assert!(matches!(
        terminal_outcome(kept.last_line.as_deref(), 1),
        Err(RuntimeUpdateTransportError::Interrupted(1))
    ));
}

#[tokio::test]
async fn an_end_for_a_phase_that_is_not_open_changes_nothing() {
    let (_, _, spans) = read(
        "macro-agent-runtime-phase=switch:start
macro-agent-runtime-phase=drain_wait:end
macro-agent-runtime-phase=switch:end
",
    )
    .await;

    let phases: Vec<_> = spans
        .iter()
        .filter(|span| span.name != "computer.runtime_update.guest")
        .map(|span| (span.name.to_string(), attribute(span, "completed")))
        .collect();
    assert_eq!(
        phases,
        vec![(
            "computer.runtime_update.switch".to_owned(),
            Some("true".to_owned())
        )]
    );
}

#[test]
fn manager_failure_does_not_turn_an_interrupted_runtime_update_into_refusal() {
    assert!(matches!(
        terminal_outcome(Some("restarting agent with bundle"), 1),
        Err(RuntimeUpdateTransportError::Interrupted(1))
    ));
    assert!(matches!(
        terminal_outcome(None, 1),
        Err(RuntimeUpdateTransportError::Interrupted(1))
    ));
    assert!(matches!(
        terminal_outcome(Some("macro-agent-runtime-result=1"), 1),
        Ok(RuntimeUpdateOutcome::Refused)
    ));
}

#[test]
fn a_busy_or_incompatible_guest_ends_the_update_without_changing_it() {
    assert!(matches!(
        terminal_outcome(Some("macro-agent-runtime-result=5"), 5),
        Ok(RuntimeUpdateOutcome::Busy)
    ));
    assert!(matches!(
        terminal_outcome(Some("macro-agent-runtime-result=6"), 6),
        Ok(RuntimeUpdateOutcome::Incompatible)
    ));
    assert!(matches!(
        terminal_outcome(Some("macro-agent-runtime-result=4"), 4),
        Err(RuntimeUpdateTransportError::Interrupted(4))
    ));
}

#[tokio::test]
async fn a_refused_update_records_the_guests_reason_on_its_span() {
    let (kept, _, spans) = read(
        "macro-agent-runtime-phase=download:start\n\
         macro-agent-runtime-phase=download:end\n\
         macro-agent-runtime-reason=baseline has no matching chat readiness receipt\n\
         macro-agent-runtime-result=1\n",
    )
    .await;

    assert_eq!(
        kept.reason.as_deref(),
        Some("baseline has no matching chat readiness receipt")
    );
    let guest = spans
        .iter()
        .find(|span| span.name == "computer.runtime_update.guest")
        .unwrap();
    assert_eq!(
        attribute(guest, "reason").as_deref(),
        Some("baseline has no matching chat readiness receipt")
    );
    assert!(matches!(
        terminal_outcome(kept.last_line.as_deref(), 1),
        Ok(RuntimeUpdateOutcome::Refused)
    ));
}
