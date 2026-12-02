use super::*;
use opentelemetry::trace::TracerProvider;
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
use tracing_subscriber::prelude::*;

#[test]
fn durable_work_adopts_parent_before_entering_and_running_callbacks_link() {
    global::set_text_map_propagator(opentelemetry_sdk::propagation::TraceContextPropagator::new());
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let parent = "00-11111111111111111111111111111111-2222222222222222-01";
    tracing::subscriber::with_default(subscriber, || {
        let span = tracing::info_span!(
            "durable.work",
            computer_id = "00000000-0000-4000-8000-000000000001",
            otel.status_code = tracing::field::Empty
        );
        attach(&span, Some(parent));
        let _entered = span.enter();
        assert!(
            traceparent()
                .expect("context is injected")
                .starts_with("00-11111111111111111111111111111111-")
        );
        effect_failed("create");
        let callback = tracing::info_span!("callback");
        let _entered_callback = callback.enter();
        resume(Some(
            "00-33333333333333333333333333333333-4444444444444444-01",
        ));
    });
    provider.force_flush().expect("flush spans");
    let spans = exporter.get_finished_spans().expect("read spans");
    let work = spans
        .iter()
        .find(|span| span.name == "durable.work")
        .expect("work span");
    assert_eq!(
        work.span_context.trace_id().to_string(),
        "11111111111111111111111111111111"
    );
    assert_eq!(work.parent_span_id.to_string(), "2222222222222222");
    assert!(matches!(
        work.status,
        opentelemetry::trace::Status::Error { .. }
    ));
    let callback = spans
        .iter()
        .find(|span| span.name == "callback")
        .expect("callback span");
    assert_eq!(callback.links.links.len(), 1);
    assert_eq!(
        callback.links.links[0].span_context.trace_id().to_string(),
        "33333333333333333333333333333333"
    );
}

fn attributes() -> SetupAttributes {
    SetupAttributes {
        computer_id: "00000000-0000-4000-8000-000000000001".to_owned(),
        team_id: "00000000-0000-4000-8000-000000000002".to_owned(),
        catalog_entry: "standard@2026-11".to_owned(),
        host_id: Some("00000000-0000-4000-8000-000000000003".to_owned()),
        generation: 1,
        billing_kind: "stripe",
    }
}

#[test]
fn setup_waits_export_recorded_times_under_the_purchase_trace() {
    use crate::domain::lifecycle::Phase;
    use crate::domain::setup::SetupTimeline;
    use chrono::TimeZone;

    global::set_text_map_propagator(opentelemetry_sdk::propagation::TraceContextPropagator::new());
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let at = |seconds: i64| {
        chrono::Utc
            .timestamp_opt(1_800_000_000 + seconds, 0)
            .unwrap()
    };
    let mut setup = SetupTimeline::started(at(0));
    let mut finished = setup.advance(
        &Phase::Provisioning { start: true },
        false,
        false,
        crate::domain::setup::PaymentProgress::Settled,
        at(5),
    );
    finished.extend(setup.advance(
        &Phase::Booting,
        false,
        false,
        crate::domain::setup::PaymentProgress::Settled,
        at(20),
    ));
    finished.extend(setup.advance(
        &Phase::Running,
        true,
        false,
        crate::domain::setup::PaymentProgress::Settled,
        at(80),
    ));

    setup_waits(
        &provider.tracer("test"),
        Some("00-11111111111111111111111111111111-2222222222222222-01"),
        &setup,
        &finished,
        &attributes(),
    );

    provider.force_flush().expect("flush spans");
    let spans = exporter.get_finished_spans().expect("read spans");
    let names: Vec<_> = spans.iter().map(|span| span.name.to_string()).collect();
    assert_eq!(
        names,
        [
            "computer.setup.payment",
            "computer.setup.create",
            "computer.setup.boot",
            "computer.setup"
        ]
    );
    for span in &spans {
        assert_eq!(
            span.span_context.trace_id().to_string(),
            "11111111111111111111111111111111"
        );
        assert_eq!(span.parent_span_id.to_string(), "2222222222222222");
        assert!(
            span.attributes
                .iter()
                .any(|value| value.key.as_str() == "computer_id"
                    && value.value.as_str() == "00000000-0000-4000-8000-000000000001")
        );
    }
    let boot = &spans[2];
    assert_eq!(boot.start_time, std::time::SystemTime::from(at(20)));
    assert_eq!(boot.end_time, std::time::SystemTime::from(at(80)));
    let total = &spans[3];
    assert_eq!(total.start_time, std::time::SystemTime::from(at(0)));
    assert_eq!(total.end_time, std::time::SystemTime::from(at(80)));
}

#[test]
fn effect_queued_spans_the_wait_from_queue_to_start_under_the_purchase_trace() {
    use chrono::TimeZone;

    global::set_text_map_propagator(opentelemetry_sdk::propagation::TraceContextPropagator::new());
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let queued_at = chrono::Utc.timestamp_opt(1_800_000_000, 0).unwrap();
    let started_at = chrono::Utc.timestamp_opt(1_800_000_002, 0).unwrap();

    effect_queued(
        &provider.tracer("test"),
        Some("00-11111111111111111111111111111111-2222222222222222-01"),
        &EffectQueued {
            effect_id: 40,
            computer_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            phase: "create",
            queued_at,
            started_at,
        },
    );

    provider.force_flush().expect("flush spans");
    let spans = exporter.get_finished_spans().expect("read spans");
    assert_eq!(spans.len(), 1);
    let span = &spans[0];
    assert_eq!(span.name, "computer.effect.queued");
    assert_eq!(
        span.span_context.trace_id().to_string(),
        "11111111111111111111111111111111"
    );
    assert_eq!(span.parent_span_id.to_string(), "2222222222222222");
    assert_eq!(span.start_time, std::time::SystemTime::from(queued_at));
    assert_eq!(span.end_time, std::time::SystemTime::from(started_at));
    assert!(
        span.attributes
            .iter()
            .any(|value| value.key.as_str() == "effect" && value.value.as_str() == "create")
    );
}

#[test]
fn work_joins_the_purchase_trace_only_during_the_first_start() {
    use crate::domain::ids::HostId;
    use crate::domain::lifecycle::{Billing, BillingPolicy, Context, Phase, provision};

    global::set_text_map_propagator(opentelemetry_sdk::propagation::TraceContextPropagator::new());
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let host = HostId::new(uuid::Uuid::from_u128(3));
    let now = chrono::Utc::now();
    let (mut state, _) = provision(
        Billing::Comped {
            reason: "telemetry".to_owned(),
        },
        crate::domain::setup::SetupTimeline::started(now),
        None,
        false,
        Context {
            host,
            enrollment_generation: Default::default(),
            now,
            host_has_room: true,
            policy: BillingPolicy::from_days(14, 7).unwrap(),
        },
    );
    state.provision_traceparent =
        Some("00-11111111111111111111111111111111-2222222222222222-01".to_owned());
    tracing::subscriber::with_default(subscriber, || {
        let during = tracing::info_span!("during");
        adopt(&during, &state);
        drop(during.enter());
        let setup = state
            .setup
            .as_mut()
            .expect("provisioned computers time setup");
        setup.advance(
            &Phase::Running,
            true,
            false,
            crate::domain::setup::PaymentProgress::Settled,
            now,
        );
        // macrod connected, but the agent teammate hasn't reported online:
        // handing it over is still part of the first start.
        state.awaiting_agent = true;
        let awaiting_agent = tracing::info_span!("awaiting_agent");
        adopt(&awaiting_agent, &state);
        drop(awaiting_agent.enter());
        state.awaiting_agent = false;
        let after = tracing::info_span!("after");
        adopt(&after, &state);
        drop(after.enter());
    });
    drop(provider.force_flush());
    let spans = exporter.get_finished_spans().expect("read spans");
    let during = spans.iter().find(|span| span.name == "during").unwrap();
    assert_eq!(
        during.span_context.trace_id().to_string(),
        "11111111111111111111111111111111"
    );
    let awaiting_agent = spans
        .iter()
        .find(|span| span.name == "awaiting_agent")
        .unwrap();
    assert_eq!(
        awaiting_agent.span_context.trace_id().to_string(),
        "11111111111111111111111111111111"
    );
    let after = spans.iter().find(|span| span.name == "after").unwrap();
    assert_ne!(
        after.span_context.trace_id().to_string(),
        "11111111111111111111111111111111"
    );
    assert_eq!(after.links.links.len(), 1);
}

#[test]
fn traceparents_are_validated_without_a_propagator() {
    assert!(is_valid_traceparent(
        "00-11111111111111111111111111111111-2222222222222222-01"
    ));
    assert!(!is_valid_traceparent(
        "00-00000000000000000000000000000000-2222222222222222-01"
    ));
    assert!(!is_valid_traceparent(
        "00-11111111111111111111111111111111-0000000000000000-01"
    ));
    assert!(!is_valid_traceparent("00-xyz-2222222222222222-01"));
    assert!(!is_valid_traceparent("traceparent"));
}

#[test]
fn capacity_gauges_each_host_and_the_fleet_sum() {
    use opentelemetry::metrics::MeterProvider as _;
    use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData};
    use opentelemetry_sdk::metrics::{InMemoryMetricExporter, PeriodicReader, SdkMeterProvider};

    let exporter = InMemoryMetricExporter::default();
    let provider = SdkMeterProvider::builder()
        .with_reader(PeriodicReader::builder(exporter.clone()).build())
        .build();
    let host = |n: u128, name: &str, awake: u32, sold: u32| crate::domain::models::Host {
        id: crate::domain::lifecycle::HostId::new(uuid::Uuid::from_u128(n)),
        name: crate::domain::models::HostName::try_new(name).unwrap(),
        awake_capacity_units: awake,
        sold_capacity_units: sold,
    };
    capacity(
        &provider.meter("test"),
        &[
            HostAllocation {
                host: host(1, "box-1", 3, 9),
                sold_units: 8,
                vcpus: 32,
                memory_gib: 64,
                disk_gib: 800,
            },
            HostAllocation {
                host: host(2, "box-2", 3, 9),
                sold_units: 1,
                vcpus: 4,
                memory_gib: 8,
                disk_gib: 100,
            },
        ],
    );
    provider.force_flush().unwrap();

    let mut points = Vec::new();
    for resource in exporter.get_finished_metrics().unwrap() {
        for scope in resource.scope_metrics() {
            for metric in scope.metrics() {
                let AggregatedMetrics::U64(MetricData::Gauge(gauge)) = metric.data() else {
                    panic!("{} is not a u64 gauge", metric.name());
                };
                for point in gauge.data_points() {
                    let mut attributes: Vec<String> = point
                        .attributes()
                        .map(|kv| format!("{}={}", kv.key, kv.value))
                        .collect();
                    attributes.sort();
                    points.push(format!(
                        "{} {} {}",
                        metric.name(),
                        attributes.join(","),
                        point.value()
                    ));
                }
            }
        }
    }
    points.sort();

    let fleet: Vec<&str> = points
        .iter()
        .map(String::as_str)
        .filter(|point| point.contains("scope=fleet"))
        .collect();
    assert_eq!(
        fleet,
        vec![
            "computer.capacity.allocated resource=disk_gib,scope=fleet 900",
            "computer.capacity.allocated resource=memory_gib,scope=fleet 72",
            "computer.capacity.allocated resource=sold_units,scope=fleet 9",
            "computer.capacity.allocated resource=vcpus,scope=fleet 36",
            "computer.capacity.total resource=sold_units,scope=fleet 18",
        ]
    );
    assert!(points.contains(
        &"computer.capacity.allocated host=box-1,host_id=00000000-0000-0000-0000-000000000001,resource=sold_units,scope=host 8"
            .to_owned()
    ));
    assert!(points.contains(
        &"computer.capacity.total host=box-2,host_id=00000000-0000-0000-0000-000000000002,resource=sold_units,scope=host 9"
            .to_owned()
    ));
    // Hosts record no disk capacity, so disk has an allocation and no total.
    assert!(
        !points
            .iter()
            .any(|point| point.starts_with("computer.capacity.total")
                && point.contains("resource=disk_gib"))
    );
    assert_eq!(points.len(), 15);
}

#[tokio::test]
async fn invite_purchase_phases_keep_the_parent_and_redact_errors() {
    use tracing::instrument::WithSubscriber as _;

    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));

    async {
        async {
            let result = invite_purchase_phase(true, "price", async { Ok::<_, ()>(12) }).await;
            assert_eq!(result, Ok(12));

            let result = invite_purchase_phase(true, "commit", async {
                Err::<(), _>("synthetic diagnostic must stay private")
            })
            .await;
            assert_eq!(result, Err("synthetic diagnostic must stay private"));

            let result = invite_purchase_phase(false, "commit", async { Ok::<_, ()>(()) }).await;
            assert_eq!(result, Ok(()));
        }
        .instrument(tracing::info_span!("team_agents.create"))
        .await;
    }
    .with_subscriber(subscriber)
    .await;

    provider.force_flush().expect("flush spans");
    let spans = exporter.get_finished_spans().expect("purchase trace");
    let invite = spans
        .iter()
        .find(|span| span.name == "team_agents.create")
        .expect("invite root");
    let phases: Vec<_> = spans
        .iter()
        .filter(|span| span.name == "computer.purchase.invite_phase")
        .collect();
    assert_eq!(phases.len(), 2);
    for (span, phase, outcome) in [(phases[0], "price", "ok"), (phases[1], "commit", "error")] {
        assert_eq!(span.parent_span_id, invite.span_context.span_id());
        assert_eq!(span.span_context.trace_id(), invite.span_context.trace_id());
        assert!(span.attributes.contains(&KeyValue::new("phase", phase)));
        assert!(span.attributes.contains(&KeyValue::new("outcome", outcome)));
        assert!(!format!("{span:?}").contains("synthetic diagnostic must stay private"));
        assert!(span.events.is_empty());
    }
    assert_eq!(phases[0].status, opentelemetry::trace::Status::Unset);
    assert_eq!(phases[1].status, opentelemetry::trace::Status::error(""));
}
