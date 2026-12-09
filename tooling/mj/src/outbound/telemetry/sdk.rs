//! A [`Batch`] through the OpenTelemetry SDK and its OTLP/HTTP exporters.

use std::borrow::Cow;
use std::time::Duration;

use local_telemetry_config::Token;
use opentelemetry::metrics::MeterProvider as _;
use opentelemetry::trace::{
    SpanContext, SpanId, SpanKind, Status, TraceFlags, TraceId, TraceState,
};
use opentelemetry::{Array, InstrumentationScope, KeyValue, StringValue, Value};
use opentelemetry_otlp::{
    Compression, MetricExporter, Protocol, SpanExporter, WithExportConfig, WithHttpConfig,
};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::{PeriodicReader, SdkMeterProvider, Temporality};
use opentelemetry_sdk::trace::{SpanData as SdkSpanData, SpanEvents, SpanExporter as _, SpanLinks};

use crate::core::report::{AttributeValue, Attributes, Batch, Metric, SpanData};
use crate::outbound::config::CollectorUrl;
use crate::outbound::telemetry::EXPORT_BUDGET;
use crate::outbound::telemetry::http_client::UreqClient;

const SCOPE_NAME: &str = "mj";
const TRACES_PATH: &str = "/v1/traces";
const METRICS_PATH: &str = "/v1/metrics";

#[derive(Debug, thiserror::Error)]
pub enum SdkError {
    #[error("cannot build the exporter: {0}")]
    Build(#[from] opentelemetry_otlp::ExporterBuildError),
    #[error("{0}")]
    Export(#[from] opentelemetry_sdk::error::OTelSdkError),
    #[error("a trace or span id is not hex")]
    Id,
}

/// Where and how to send. Holds the token, so it has no `Debug`.
#[derive(Clone)]
pub struct Target {
    traces_url: Option<String>,
    metrics_url: String,
    client: UreqClient,
}

impl Target {
    pub fn new(endpoint: &CollectorUrl, token: Option<&Token>, traces: bool) -> Target {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(EXPORT_BUDGET))
            .build()
            .into();

        Target {
            traces_url: traces.then(|| endpoint.route(TRACES_PATH)),
            metrics_url: endpoint.route(METRICS_PATH),
            client: UreqClient::new(agent, token.map(Token::expose)),
        }
    }

    /// Whether the collector refused the token.
    pub fn token_rejected(&self) -> bool {
        self.client.token_rejected()
    }
}

/// Exports the batch's span, then its metrics. One after the other, they
/// reuse the connection the start of the run opened instead of paying a
/// second TLS handshake.
pub fn export(target: &Target, batch: Batch) -> Result<(), SdkError> {
    let resource = resource(&batch.resource);
    if let (Some(span), Some(url)) = (batch.span, target.traces_url.as_deref()) {
        export_span(target, url, &resource, span)?;
    }
    if !batch.metrics.is_empty() {
        export_metrics(target, resource, &batch.metrics)?;
    }
    Ok(())
}

fn export_span(
    target: &Target,
    url: &str,
    resource: &Resource,
    span: SpanData,
) -> Result<(), SdkError> {
    let mut exporter = SpanExporter::builder()
        .with_http()
        .with_http_client(target.client.clone())
        .with_protocol(Protocol::HttpBinary)
        .with_endpoint(url)
        // Set here, so `OTEL_EXPORTER_OTLP_COMPRESSION` can't ask for one
        // this build doesn't have.
        .with_compression(Compression::Gzip)
        .with_timeout(EXPORT_BUDGET)
        .build()?;
    exporter.set_resource(resource);
    futures_executor::block_on(exporter.export(vec![span_data(span)?]))?;
    Ok(())
}

fn export_metrics(target: &Target, resource: Resource, metrics: &[Metric]) -> Result<(), SdkError> {
    let exporter = MetricExporter::builder()
        .with_http()
        .with_http_client(target.client.clone())
        .with_protocol(Protocol::HttpBinary)
        .with_endpoint(&target.metrics_url)
        // Set here, so `OTEL_EXPORTER_OTLP_COMPRESSION` can't ask for one
        // this build doesn't have.
        .with_compression(Compression::Gzip)
        .with_timeout(EXPORT_BUDGET)
        .with_temporality(Temporality::Delta)
        .build()?;

    // One collection, on request: the interval never comes round in a run.
    let reader = PeriodicReader::builder(exporter)
        .with_interval(Duration::from_secs(24 * 60 * 60))
        .build();
    let provider = SdkMeterProvider::builder()
        .with_resource(resource)
        .with_reader(reader)
        .build();
    let meter = provider.meter_with_scope(scope());
    for metric in metrics {
        record(&meter, metric);
    }

    let flushed = provider.force_flush();
    // Shutting down would collect and export once more; the process ends
    // soon, so the provider and its idle thread are left to it.
    std::mem::forget(provider);
    flushed?;
    Ok(())
}

fn record(meter: &opentelemetry::metrics::Meter, metric: &Metric) {
    match metric {
        Metric::Histogram {
            name,
            unit,
            bounds,
            value,
            labels,
            ..
        } => meter
            .f64_histogram(*name)
            .with_unit(*unit)
            .with_boundaries(bounds.to_vec())
            .build()
            .record(*value, &key_values(labels)),
        Metric::Counter {
            name,
            unit,
            value,
            labels,
            ..
        } => meter
            .u64_counter(*name)
            .with_unit(*unit)
            .build()
            .add(*value, &key_values(labels)),
        Metric::Gauge {
            name,
            unit,
            value,
            labels,
            ..
        } => meter
            .u64_gauge(*name)
            .with_unit(*unit)
            .build()
            .record(*value, &key_values(labels)),
    }
}

fn scope() -> InstrumentationScope {
    InstrumentationScope::builder(SCOPE_NAME)
        .with_version(env!("CARGO_PKG_VERSION"))
        .build()
}

fn resource(attributes: &Attributes) -> Resource {
    Resource::builder_empty()
        .with_attributes(key_values(attributes))
        .build()
}

fn span_data(span: SpanData) -> Result<SdkSpanData, SdkError> {
    let trace_id = TraceId::from_hex(&span.trace_id).map_err(|_| SdkError::Id)?;
    let span_id = SpanId::from_hex(&span.span_id).map_err(|_| SdkError::Id)?;
    let parent_span_id = span
        .parent_span_id
        .as_deref()
        .map(SpanId::from_hex)
        .transpose()
        .map_err(|_| SdkError::Id)?;

    Ok(SdkSpanData {
        span_context: SpanContext::new(
            trace_id,
            span_id,
            TraceFlags::SAMPLED,
            false,
            TraceState::default(),
        ),
        parent_span_is_remote: parent_span_id.is_some(),
        parent_span_id: parent_span_id.unwrap_or(SpanId::INVALID),
        span_kind: SpanKind::Internal,
        name: Cow::Owned(span.name),
        start_time: span.start,
        end_time: span.end,
        attributes: key_values(&span.attributes),
        dropped_attributes_count: 0,
        events: SpanEvents::default(),
        links: SpanLinks::default(),
        status: match span.error {
            Some(message) => Status::error(message),
            None => Status::Ok,
        },
        instrumentation_scope: scope(),
    })
}

fn key_values(attributes: &Attributes) -> Vec<KeyValue> {
    attributes
        .iter()
        .map(|(key, value)| KeyValue::new(key.clone(), otel_value(value)))
        .collect()
}

fn otel_value(value: &AttributeValue) -> Value {
    match value {
        AttributeValue::Text(text) => Value::from(text.clone()),
        AttributeValue::Int(number) => Value::I64(*number),
        AttributeValue::Double(number) => Value::F64(*number),
        AttributeValue::Bool(flag) => Value::Bool(*flag),
        AttributeValue::TextList(items) => Value::Array(Array::String(
            items.iter().cloned().map(StringValue::from).collect(),
        )),
    }
}
