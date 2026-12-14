#![deny(missing_docs)]
//! This crate provides a standardized initialization process that should be used across entrypoint crates.
//! This is used to provide consistent behaviour with e.g. tracing configurations

mod datadog_fmt;
mod grafana;
mod shutdown;
mod trace_context;

#[cfg(test)]
mod test;

pub use shutdown::shutdown_signal;

use macro_env::Environment;
use macro_env_var::{env_vars, maybe_env_vars};
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::logs::SdkLoggerProvider;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::trace::SdkTracerProvider;
use rootcause::hooks::Hooks;
use rootcause_tracing::{RootcauseLayer, SpanCollector};
use tracing_log::{AsLog as _, AsTrace as _, LogTracer};
use tracing_subscriber::{
    EnvFilter, Layer, Registry,
    filter::{FilterExt, LevelFilter},
    layer::SubscriberExt,
};
use tracing_tree::HierarchicalLayer;

env_vars! {
    pub struct DdService;
    pub struct DdEnv;
}

maybe_env_vars! {
    pub struct RustLog;
    pub struct OtelExporterOtlpEndpoint;
    pub struct OtelTraceFilter;
    pub struct GrafanaOtlpEndpoint;
}

/// Build an [`EnvFilter`] from `RUST_LOG`, honoring values injected via `APP_SECRETS_JSON`.
///
/// [`EnvFilter::from_default_env`] only reads the process environment, so a `RUST_LOG` set through
/// `APP_SECRETS_JSON` (the way the rest of our config is injected, see `macro_env_var`) is ignored
/// and our tracing filter ends up wrong. This reads `RUST_LOG` the same way `macro_env_var` does —
/// `APP_SECRETS_JSON` first, then the process environment as a fallback.
/// Both branches carry an INFO floor, for the same reason
/// [`otel_trace_filter`] does. A builder with no default directive and an
/// absent or empty `RUST_LOG` yields a filter with *zero* directives, which
/// logs nothing at all - not even ERROR. A service deployed without an
/// explicit `RUST_LOG` is then silent, while its spans keep flowing, so it
/// reads as healthy-but-quiet rather than as misconfigured.
fn rust_log_env_filter() -> EnvFilter {
    match RustLog::new() {
        Some(value) => rust_log_filter(Some(&value)),
        // `from_env_lossy` reads `RUST_LOG` itself, so the process
        // environment stays behind the builder rather than a direct
        // `std::env::var` (CS-14).
        None => rust_log_builder().from_env_lossy(),
    }
}

fn rust_log_builder() -> tracing_subscriber::filter::Builder {
    EnvFilter::builder().with_default_directive(LevelFilter::INFO.into())
}

fn rust_log_filter(value: Option<&str>) -> EnvFilter {
    rust_log_builder().parse_lossy(value.unwrap_or(""))
}

/// Build an [`EnvFilter`] for the OpenTelemetry span exporter from `OTEL_TRACE_FILTER`.
///
/// Traces are filtered independently of `RUST_LOG` so that lowering log verbosity (e.g.
/// `RUST_LOG=warn`) cannot silence APM traces — `#[tracing::instrument]` spans default to INFO
/// and a global filter would drop them before the otel layer sees them. Defaults to `info` when
/// `OTEL_TRACE_FILTER` is unset or contains no valid directives.
fn otel_env_filter() -> EnvFilter {
    otel_trace_filter(OtelTraceFilter::new().as_deref())
}

fn otel_trace_filter(value: Option<&str>) -> EnvFilter {
    EnvFilter::builder()
        .with_default_directive(LevelFilter::INFO.into())
        .parse_lossy(value.unwrap_or(""))
}

fn install_rootcause_hooks() {
    Hooks::new()
        .report_creation_hook(SpanCollector::new())
        .install()
        .expect("failed to install rootcause tracing hooks");
}

/// unit struct which defines the behaviour for instantiation
#[derive(Debug)]
pub struct MacroEntrypoint {
    env: Environment,
    /// describes options that only apply in local dev
    local: LocalOptions,
    /// Dependency targets whose instrumentation can include credentials or application payloads.
    suppressed_targets: &'static [&'static str],
    /// Dependency targets whose debug and trace events can include credentials; only their
    /// info and higher events reach any sink.
    quiet_targets: &'static [&'static str],
    /// Single dependency log statements dropped from every sink.
    dropped_callsites: &'static [DroppedCallsite],
}

/// One log statement of a dependency, dropped from every sink: the event at
/// `line` of the file whose path ends with `file`, with this target and
/// level. For a statement the dependency logs at a level that misstates it (an
/// error for how a request normally ends) or with content in it, when the
/// dependency offers no way to change that.
///
/// It is matched by the callsite, never by the event's fields: a per-event
/// veto in `tracing-subscriber` 0.3 leaves the per-sink filters' state behind
/// (a debug assertion, or the next event lost in release). Name the
/// dependency's version in `file`, so an upgrade that moves the line logs the
/// statement again rather than dropping another one.
#[derive(Debug, Clone, Copy)]
pub struct DroppedCallsite {
    /// The event's target, matched exactly.
    pub target: &'static str,
    /// The event's level.
    pub level: tracing::Level,
    /// The end of the source file's path, such as `rmcp-3.9.0/src/service.rs`.
    pub file: &'static str,
    /// The source line.
    pub line: u32,
}

impl Default for MacroEntrypoint {
    fn default() -> Self {
        // Load .env file if it exists, but don't fail if it doesn't
        let _ = dotenvy::dotenv();
        MacroEntrypoint {
            env: Environment::new_or_prod(),
            local: Default::default(),
            suppressed_targets: &[],
            quiet_targets: &[],
            dropped_callsites: &[],
        }
    }
}

/// sentinel struct which guarantees that we called [MacroEntrypoint::init]
#[derive(Debug)]
pub struct InitializedEntrypoint {
    tracer_provider: Option<SdkTracerProvider>,
    logger_provider: Option<SdkLoggerProvider>,
    meter_provider: Option<SdkMeterProvider>,
}

/// Failure to flush telemetry before a serverless runtime freezes.
#[derive(Debug, thiserror::Error)]
pub enum TelemetryFlushError {
    /// The blocking flush task could not finish.
    #[error("telemetry flush task failed")]
    Task(#[from] tokio::task::JoinError),
    /// The trace exporter could not flush.
    #[error("trace flush failed")]
    Traces(#[source] opentelemetry_sdk::error::OTelSdkError),
    /// The log exporter could not flush.
    #[error("log flush failed")]
    Logs(#[source] opentelemetry_sdk::error::OTelSdkError),
    /// The metric exporter could not flush.
    #[error("metric flush failed")]
    Metrics(#[source] opentelemetry_sdk::error::OTelSdkError),
}

impl InitializedEntrypoint {
    /// Flush completed telemetry before a serverless runtime freezes, without
    /// shutting down providers needed by subsequent warm invocations.
    ///
    /// Run the blocking SDK flush off the async executor so gRPC can progress
    /// even on a single-threaded runtime. Call after invocation spans close.
    pub async fn force_flush(&self) -> Result<(), TelemetryFlushError> {
        let tracer = self.tracer_provider.clone();
        let logger = self.logger_provider.clone();
        let meter = self.meter_provider.clone();
        let (traces, logs, metrics) = tokio::task::spawn_blocking(move || {
            (
                tracer.map(|provider| provider.force_flush()),
                logger.map(|provider| provider.force_flush()),
                meter.map(|provider| provider.force_flush()),
            )
        })
        .await?;
        traces.transpose().map_err(TelemetryFlushError::Traces)?;
        logs.transpose().map_err(TelemetryFlushError::Logs)?;
        metrics.transpose().map_err(TelemetryFlushError::Metrics)?;
        Ok(())
    }

    /// Gracefully shut down the OpenTelemetry providers.
    /// This should be called before the application exits to ensure all traces and logs are flushed.
    pub fn shutdown(&self) {
        if let Some(ref provider) = self.tracer_provider
            && let Err(e) = provider.shutdown()
        {
            tracing::error!(error=?e, "failed to shutdown tracer provider");
        }
        if let Some(ref provider) = self.logger_provider
            && let Err(e) = provider.shutdown()
        {
            tracing::error!(error=?e, "failed to shutdown logger provider");
        }
        if let Some(ref provider) = self.meter_provider
            && let Err(e) = provider.shutdown()
        {
            tracing::error!(error=?e, "failed to shutdown meter provider");
        }
    }
}

impl MacroEntrypoint {
    /// Suppress credential-bearing dependency diagnostics in every sink, even if RUST_LOG enables trace.
    pub fn suppress_dependency_logs(mut self, targets: &'static [&'static str]) -> Self {
        self.suppressed_targets = targets;
        self
    }

    /// Drop debug and trace events of dependency targets whose requests can carry credentials
    /// (an MCP server logging the requests it receives), keeping their info and higher events.
    pub fn quiet_dependency_debug_logs(mut self, targets: &'static [&'static str]) -> Self {
        self.quiet_targets = targets;
        self
    }

    /// Drop single dependency log statements from every sink; see [DroppedCallsite].
    pub fn drop_dependency_callsites(mut self, callsites: &'static [DroppedCallsite]) -> Self {
        self.dropped_callsites = callsites;
        self
    }

    /// create a new instance of [Self] from an input [Environment]
    pub fn new(env: Environment) -> Self {
        Self {
            env,
            ..Default::default()
        }
    }

    /// consume self, initialize this binary, and return a proof that it was initialized [InitializedEntrypoint]
    pub fn init(self) -> InitializedEntrypoint {
        let _ = dotenvy::dotenv();
        std::panic::set_hook(Box::new(tracing_panic::panic_hook));
        install_rootcause_hooks();
        let dependency_filter = DependencyLogFilter {
            suppressed: self.suppressed_targets,
            quiet: self.quiet_targets,
            dropped: self.dropped_callsites,
        };

        match (self.env, self.local) {
            (Environment::Local, LocalOptions { tree_tracing: None }) => {
                let rust_log_filter = rust_log_env_filter();
                // Local OTLP export is opt-in. xtask injects this only for
                // trace-enabled local runs. Alongside spans, tracing events
                // ship as OTLP log records (Loki, when the collector is the
                // LGTM stack), so local logs are queryable next to the traces
                // they belong to.
                let export_otel = OtelExporterOtlpEndpoint::new().is_some();
                let tracer_provider =
                    export_otel.then(|| init_opentelemetry("local".to_string(), None));
                let logger_provider = export_otel.then(|| init_otel_logs("local".to_string()));
                let meter_provider = export_otel.then(|| init_otel_metrics("local".to_string()));

                if let Some(provider) = tracer_provider.as_ref() {
                    let otel_filter = otel_env_filter();
                    let rootcause_filter = rust_log_filter.clone().or(otel_filter.clone());
                    let otel_layer = otel_layer_with_error_mapping(provider.tracer(service_name()))
                        .with_filter(dependency_filter.and(otel_filter));
                    let log_bridge = logger_provider.as_ref().map(|p| {
                        OpenTelemetryTracingBridge::new(p)
                            .with_filter(dependency_filter.and(otel_logs_filter()))
                    });

                    Registry::default()
                        .with(RootcauseLayer.with_filter(dependency_filter.and(rootcause_filter)))
                        .with(
                            tracing_subscriber::fmt::layer()
                                .with_ansi(true)
                                .with_file(true)
                                .with_line_number(true)
                                .pretty()
                                .with_filter(dependency_filter.and(rust_log_filter)),
                        )
                        .with(otel_layer)
                        .with(log_bridge)
                        .init_with_log_bridge();
                } else {
                    Registry::default()
                        .with(
                            RootcauseLayer
                                .with_filter(dependency_filter.and(rust_log_filter.clone())),
                        )
                        .with(
                            tracing_subscriber::fmt::layer()
                                .with_ansi(true)
                                .with_file(true)
                                .with_line_number(true)
                                .pretty()
                                .with_filter(dependency_filter.and(rust_log_filter)),
                        )
                        .init_with_log_bridge();
                }

                InitializedEntrypoint {
                    tracer_provider,
                    logger_provider,
                    meter_provider,
                }
            }
            (
                Environment::Local,
                LocalOptions {
                    tree_tracing: Some(level),
                },
            ) => {
                let rust_log_filter = rust_log_env_filter();
                let subscriber = Registry::default()
                    .with(
                        RootcauseLayer.with_filter(dependency_filter.and(rust_log_filter.clone())),
                    )
                    .with(
                        HierarchicalLayer::new(level)
                            .with_filter(dependency_filter.and(rust_log_filter)),
                    );
                tracing::subscriber::set_global_default(subscriber).unwrap();
                InitializedEntrypoint {
                    tracer_provider: None,
                    logger_provider: None,
                    meter_provider: None,
                }
            }
            (Environment::Production | Environment::Develop, _) => {
                // Get environment from DD_ENV
                let env = DdEnv::new()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|_| "unknown".to_string());
                // Set only in ECS tasks that run the Alloy sidecar.
                let grafana_endpoint = GrafanaOtlpEndpoint::new();
                let meter_provider = init_otel_metrics(env.clone());
                let tracer_provider = init_opentelemetry(env, grafana_endpoint.as_deref());

                let tracer = tracer_provider.tracer(service_name());
                let rust_log_filter = rust_log_env_filter();
                let otel_filter = otel_env_filter();
                // Capture anything already enabled for logs or OTEL without enabling new callsites.
                let rootcause_filter = rust_log_filter.clone().or(otel_filter.clone());
                let otel_layer = otel_layer_with_error_mapping(tracer)
                    .with_filter(dependency_filter.and(otel_filter));

                // Build the JSON event format, then wrap it with DatadogFormat
                // to inject dd.trace_id / dd.span_id (and the W3C otel.* IDs) for
                // trace-log correlation.
                let json_format = tracing_subscriber::fmt::format::Format::default()
                    .json()
                    .with_current_span(true)
                    .with_span_list(false)
                    .flatten_event(true)
                    .with_file(true)
                    .with_line_number(true);

                let fmt_layer = tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .fmt_fields(tracing_subscriber::fmt::format::JsonFields::new())
                    .event_format(datadog_fmt::DatadogFormat { inner: json_format })
                    .with_filter(dependency_filter.and(rust_log_filter));

                Registry::default()
                    .with(RootcauseLayer.with_filter(dependency_filter.and(rootcause_filter)))
                    .with(fmt_layer)
                    .with(otel_layer)
                    .init_with_log_bridge();

                // Prod/develop logs reach Datadog as JSON on stdout (the fmt
                // layer above); no OTLP log export there.
                InitializedEntrypoint {
                    tracer_provider: Some(tracer_provider),
                    logger_provider: None,
                    meter_provider: Some(meter_provider),
                }
            }
        }
    }

    /// begin modifying the options for the local environment
    pub fn local(self) -> LocalOptionsBuilder {
        LocalOptionsBuilder {
            prev: self,
            next: Default::default(),
        }
    }
}

/// Default OpenTelemetry export endpoint: the Datadog agent sidecar in prod/develop.
const DEFAULT_OTLP_ENDPOINT: &str = "http://127.0.0.1:4317";

/// Wraps the OTel layer so `tracing::error!` events on a span (e.g.
/// `macro_tower_layers::CustomOnFailure`'s "response failed", or an
/// `#[instrument(err)]` failure) become an OTLP exception with a message and
/// stack trace, and set the span's error status message. Without these, a
/// span can be marked errored (from the HTTP status) with no `error.message`
/// / `error.stack` for Datadog to show — "Missing error message and stack
/// trace" in the UI.
fn otel_layer_with_error_mapping<S>(
    tracer: opentelemetry_sdk::trace::SdkTracer,
) -> tracing_opentelemetry::OpenTelemetryLayer<S, opentelemetry_sdk::trace::SdkTracer>
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    tracing_opentelemetry::layer()
        .with_tracer(tracer)
        .with_error_events_to_exceptions(true)
        .with_error_events_to_status(true)
        .with_error_fields_to_exceptions(true)
        .with_error_records_to_exceptions(true)
        .with_location(true)
}

/// The service name reported on traces: `DD_SERVICE` when set, otherwise the
/// current executable's file name so each service is distinguishable locally.
fn service_name() -> String {
    if let Ok(service) = DdService::new() {
        return service.to_string();
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "unknown-service".to_string())
}

fn otel_endpoint() -> String {
    OtelExporterOtlpEndpoint::new()
        .map(|e| e.to_string())
        .unwrap_or_else(|| DEFAULT_OTLP_ENDPOINT.to_string())
}

fn otel_resource(deployment_environment: String) -> opentelemetry_sdk::Resource {
    opentelemetry_sdk::Resource::builder()
        .with_service_name(service_name())
        .with_attribute(opentelemetry::KeyValue::new(
            "deployment.environment",
            deployment_environment,
        ))
        .build()
}

fn init_opentelemetry(
    deployment_environment: String,
    grafana_endpoint: Option<&str>,
) -> SdkTracerProvider {
    // W3C trace-context propagation: lets macro_tower_layers parent request
    // spans under an incoming `traceparent` (e.g. from the web app or a
    // Cloudflare Worker), and service clients propagate context onward.
    opentelemetry::global::set_text_map_propagator(trace_context::TraceContextLevel2::default());

    let exporter = opentelemetry_otlp::SpanExporter::builder()
        .with_tonic()
        .with_endpoint(otel_endpoint())
        .build()
        .expect("failed to create OTLP span exporter");

    let mut provider = SdkTracerProvider::builder()
        .with_batch_exporter(exporter)
        .with_resource(otel_resource(deployment_environment));

    // Keep the original exporter and its queue independent. The second batch
    // processor copies the same finished spans without changing IDs or sampling.
    if let Some(endpoint) = grafana_endpoint.filter(|endpoint| !endpoint.trim().is_empty()) {
        match opentelemetry_otlp::SpanExporter::builder()
            .with_tonic()
            .with_endpoint(endpoint)
            .with_timeout(std::time::Duration::from_secs(2))
            .build()
        {
            Ok(exporter) => {
                // At most one in-flight and one queued batch: two two-second
                // exports fit within the SDK's five-second shutdown timeout.
                let processor = opentelemetry_sdk::trace::BatchSpanProcessor::builder(
                    grafana::GrafanaSpanExporter(exporter),
                )
                .with_batch_config(
                    opentelemetry_sdk::trace::BatchConfigBuilder::default()
                        .with_max_queue_size(512)
                        .with_max_export_batch_size(512)
                        .build(),
                )
                .build();
                provider = provider.with_span_processor(processor);
            }
            // Tracing is not installed yet. Optional export must not prevent startup.
            Err(error) => eprintln!("Grafana trace exporter unavailable: {error}"),
        }
    }

    let provider = provider.build();
    // Spans with recorded start/end times (durable waits) use the OpenTelemetry
    // API directly; route them through the same exporters as tracing spans.
    opentelemetry::global::set_tracer_provider(provider.clone());
    provider
}

/// OTLP log export for the [`OpenTelemetryTracingBridge`]: tracing events
/// become log records (with trace/span correlation) at the same endpoint the
/// spans go to. Local-only today — see the prod arm of [`MacroEntrypoint::init`].
fn init_otel_logs(deployment_environment: String) -> SdkLoggerProvider {
    let exporter = opentelemetry_otlp::LogExporter::builder()
        .with_tonic()
        .with_endpoint(otel_endpoint())
        .build()
        .expect("failed to create OTLP log exporter");

    SdkLoggerProvider::builder()
        .with_batch_exporter(exporter)
        .with_resource(otel_resource(deployment_environment))
        .build()
}

/// OTLP metric export at the same endpoint the spans go to, installed as the
/// global meter provider so a service's `opentelemetry::global::meter`
/// instruments reach it. The SDK's periodic reader collects and exports every
/// 60 seconds; a service that records nothing exports nothing.
fn init_otel_metrics(deployment_environment: String) -> SdkMeterProvider {
    let exporter = opentelemetry_otlp::MetricExporter::builder()
        .with_tonic()
        .with_endpoint(otel_endpoint())
        .build()
        .expect("failed to create OTLP metric exporter");

    let provider = SdkMeterProvider::builder()
        .with_periodic_exporter(exporter)
        .with_resource(otel_resource(deployment_environment))
        .build();
    opentelemetry::global::set_meter_provider(provider.clone());
    provider
}

/// Filter for the log bridge: mirror `RUST_LOG` verbosity, but never feed the
/// exporter's own internals back into it — the OTel/tonic stack logs through
/// `tracing`, so exporting those events would emit more of them (a
/// telemetry-induced-telemetry loop).
fn otel_logs_filter() -> EnvFilter {
    let mut filter = rust_log_env_filter();
    for directive in [
        "opentelemetry=off",
        "opentelemetry_sdk=off",
        "opentelemetry_otlp=off",
        "tonic=off",
        "h2=off",
        "hyper=off",
    ] {
        filter = filter.add_directive(directive.parse().expect("static directive parses"));
    }
    filter
}

/// builder struct for modifying the local environment options
pub struct LocalOptionsBuilder {
    prev: MacroEntrypoint,
    next: LocalOptions,
}

impl LocalOptionsBuilder {
    /// change the options for tree_tracing
    pub fn tree_tracing(mut self, val: Option<usize>) -> Self {
        self.next.tree_tracing = val;
        self
    }

    /// finish modifying the options for the local environment
    pub fn build(self) -> MacroEntrypoint {
        MacroEntrypoint {
            env: self.prev.env,
            local: self.next,
            suppressed_targets: self.prev.suppressed_targets,
            quiet_targets: self.prev.quiet_targets,
            dropped_callsites: self.prev.dropped_callsites,
        }
    }
}

#[derive(Debug, Default)]
struct LocalOptions {
    tree_tracing: Option<usize>,
}

/// The filter for dependency diagnostics: drops suppressed targets, quiet
/// targets below info, and dropped callsites, by callsite.
///
/// It is combined into every sink's own filter (`dependency_filter.and(..)`),
/// never added as a layer of its own: a layer without a filter enables every
/// callsite it doesn't refuse, so `tracing::enabled!(Level::TRACE)` would hold
/// at `RUST_LOG=info`. Dependencies then build their trace payloads for
/// nothing, and code that refuses to run while a payload dump is enabled
/// (Gemini 4 in `agent_loop`) refuses every call.
#[derive(Debug, Clone, Copy)]
struct DependencyLogFilter {
    suppressed: &'static [&'static str],
    quiet: &'static [&'static str],
    dropped: &'static [DroppedCallsite],
}

/// Makes a subscriber the process's global one at startup and sends `log`
/// records to it through [`LogBridge`], where `SubscriberInitExt::init` installs
/// a bare [`LogTracer`].
trait InitWithLogBridge {
    fn init_with_log_bridge(self);
}

impl<S: tracing::Subscriber + Send + Sync + 'static> InitWithLogBridge for S {
    fn init_with_log_bridge(self) {
        tracing::subscriber::set_global_default(self)
            .expect("the tracing subscriber is set once, at startup");
        log::set_boxed_logger(Box::new(LogBridge::default()))
            .expect("the log bridge is set once, at startup");
        log::set_max_level(LevelFilter::current().as_log());
    }
}

/// Sends `log` records to the `tracing` subscriber like [`LogTracer`], but
/// answers whether a level is on (`log::log_enabled!`) from the level alone.
///
/// [`LogTracer`] asks the subscriber, and `tracing-subscriber` 0.3's per-sink
/// filters keep their answers for the event that should follow. When none
/// follows (sqlx asks before every query, then logs nothing when no sink takes
/// it), the next span or event on the thread whose callsite every sink always
/// takes, so no filter is asked again, reaches no sink: a request's
/// `rpc.server` span went missing, and its children started a trace of their
/// own. Both answers check the level ceiling first, and past it the global
/// subscriber here, whose filters are all per sink, answered true while any
/// sink exists: dependencies get the same answer.
///
/// `tracing::enabled!` with no event after it can leave the same answers
/// behind when the sinks' filters disagree; this doesn't cover it.
#[derive(Default)]
struct LogBridge(LogTracer);

impl log::Log for LogBridge {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level().as_trace() <= LevelFilter::current()
    }

    fn log(&self, record: &log::Record<'_>) {
        // Under the ceiling, `LogTracer` asks the subscriber and then sends the
        // record as an event even when no sink takes it, and each sink's
        // `on_event` clears the answer it kept. That holds while no layer vetoes
        // an event in `event_enabled`, which skips `on_event`.
        self.0.log(record);
    }

    fn flush(&self) {}
}

impl DependencyLogFilter {
    fn allows(&self, metadata: &tracing::Metadata<'_>) -> bool {
        dependency_logs_allowed(self.suppressed, self.quiet, metadata)
            && !is_dropped_callsite(self.dropped, metadata)
    }
}

impl<S> tracing_subscriber::layer::Filter<S> for DependencyLogFilter {
    fn enabled(
        &self,
        metadata: &tracing::Metadata<'_>,
        _: &tracing_subscriber::layer::Context<'_, S>,
    ) -> bool {
        self.allows(metadata)
    }

    fn callsite_enabled(
        &self,
        metadata: &'static tracing::Metadata<'static>,
    ) -> tracing::subscriber::Interest {
        // Every rule reads only the callsite's metadata, so the answer is final.
        if self.allows(metadata) {
            tracing::subscriber::Interest::always()
        } else {
            tracing::subscriber::Interest::never()
        }
    }
}

fn is_dropped_callsite(dropped: &[DroppedCallsite], metadata: &tracing::Metadata<'_>) -> bool {
    metadata.is_event()
        && dropped.iter().any(|callsite| {
            metadata.target() == callsite.target
                && *metadata.level() == callsite.level
                && metadata.line() == Some(callsite.line)
                && metadata
                    .file()
                    .is_some_and(|file| file.ends_with(callsite.file))
        })
}

fn dependency_logs_allowed(
    suppressed: &[&str],
    quiet: &[&str],
    metadata: &tracing::Metadata<'_>,
) -> bool {
    let target = metadata.target();
    !matches_target(suppressed, target)
        && (*metadata.level() <= tracing::Level::INFO
            || !metadata.is_event()
            || !matches_target(quiet, target))
}

fn matches_target(prefixes: &[&str], target: &str) -> bool {
    prefixes.iter().any(|prefix| {
        target == *prefix
            || target
                .strip_prefix(prefix)
                .is_some_and(|suffix| suffix.starts_with("::"))
    })
}
