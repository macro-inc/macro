//! The daemon's spans, to the deployment's telemetry intake over OTLP/HTTP,
//! as macrod sends its own (`crates/ai/teammates/macrod/src/telemetry.rs`).
//! Only `teammates.guest.*` spans leave the computer; logs go to stderr.

use opentelemetry::trace::TracerProvider as _;
use opentelemetry_otlp::{WithExportConfig as _, WithHttpConfig as _};
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing_subscriber::{Layer as _, layer::SubscriberExt as _, util::SubscriberInitExt as _};

use super::state::StoredDeployment;

const SERVICE_NAME: &str = "teammate-guest";
/// The header a computer names itself in to its telemetry intake (macrod's
/// `COMPUTER_HEADER`).
const COMPUTER_HEADER: &str = "x-macro-computer-id";
const SPAN_PREFIX: &str = "teammates.guest.";
const TRACEPARENT: &str = "traceparent";
const DEPLOYMENT_ENVIRONMENT: &str = "deployment.environment";

/// The current span's W3C context on an outbound request, as
/// `macro_tower_layers::inject_trace_headers` does; not that crate itself,
/// which would bring tower and axum into the guest's build.
pub(crate) fn inject_trace_headers(headers: &mut http::HeaderMap) {
    use tracing_opentelemetry::OpenTelemetrySpanExt as _;

    let context = tracing::Span::current().context();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&context, &mut opentelemetry_http::HeaderInjector(headers));
    });
}

/// Make `span` a child of the harness span a valid `traceparent` names, as
/// `macro_tower_layers::adopt_remote_parent` does for a header; without one
/// it stays as it was. Call it before the span is entered or given a child.
pub(crate) fn adopt_remote_parent(span: &tracing::Span, traceparent: Option<&str>) {
    use opentelemetry::trace::TraceContextExt as _;
    use tracing_opentelemetry::OpenTelemetrySpanExt as _;

    let Some(traceparent) = traceparent else {
        return;
    };
    let carrier =
        std::collections::HashMap::from([(TRACEPARENT.to_owned(), traceparent.to_owned())]);
    let parent =
        opentelemetry::global::get_text_map_propagator(|propagator| propagator.extract(&carrier));
    if parent.span().span_context().is_valid() {
        let _ = span.set_parent(parent);
    }
}

/// Flushes the exporter when dropped.
pub(crate) struct Telemetry(Option<SdkTracerProvider>);

impl Drop for Telemetry {
    fn drop(&mut self) {
        if let Some(provider) = &self.0
            && let Err(error) = provider.shutdown()
        {
            eprintln!("teammate guest telemetry shutdown failed: {error}");
        }
    }
}

/// What the daemon's spans say about where they come from: its computer, and
/// its deployment as `deployment.environment`, which Datadog reads as `env`
/// (`macro_entrypoint` tags the services' spans the same way).
pub(crate) fn resource(deployment: &StoredDeployment) -> opentelemetry_sdk::Resource {
    opentelemetry_sdk::Resource::builder()
        .with_service_name(SERVICE_NAME)
        .with_attributes([
            opentelemetry::KeyValue::new("computer_id", deployment.computer_id.to_string()),
            opentelemetry::KeyValue::new(
                DEPLOYMENT_ENVIRONMENT,
                deployment.environment.to_string(),
            ),
        ])
        .build()
}

/// Install the process's tracing: stderr, and the intake when there is a
/// deployment and it has one.
pub(crate) fn install(deployment: Option<&StoredDeployment>) -> Telemetry {
    let provider = deployment.and_then(|deployment| {
        let computer = deployment.computer_id.to_string();
        let url = deployment.telemetry_url.as_ref()?;
        let exporter = opentelemetry_otlp::SpanExporter::builder()
            .with_http()
            .with_endpoint(format!("{}/v1/traces", url.as_str().trim_end_matches('/')))
            .with_headers([(COMPUTER_HEADER.to_owned(), computer)].into())
            .build()
            .inspect_err(|error| eprintln!("teammate guest telemetry is off: {error}"))
            .ok()?;
        Some(
            SdkTracerProvider::builder()
                .with_resource(resource(deployment))
                .with_batch_exporter(exporter)
                .build(),
        )
    });
    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let exported = provider.as_ref().map(|provider| {
        tracing_opentelemetry::layer()
            .with_tracer(provider.tracer(SERVICE_NAME))
            .with_filter(tracing_subscriber::filter::filter_fn(|metadata| {
                metadata.is_span() && metadata.name().starts_with(SPAN_PREFIX)
            }))
    });
    let stderr = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        );
    tracing_subscriber::registry()
        .with(stderr)
        .with(exported)
        .init();
    Telemetry(provider)
}
