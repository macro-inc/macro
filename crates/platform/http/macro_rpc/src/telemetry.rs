//! One span per call on each side, named and attributed as the
//! OpenTelemetry RPC conventions ask (`rpc.system`, `rpc.service`,
//! `rpc.method`, `rpc.grpc.status_code`; the server's also `rpc.caller`, the
//! caller's [`PeerIdentity`](crate::server::PeerIdentity)), and W3C trace context carried in
//! the call's metadata: the client injects `traceparent`, the server adopts
//! it before its span starts.

use std::task::{Context, Poll};
use std::time::Duration;

use http::HeaderMap;
use tower_http::classify::{GrpcErrorsAsFailures, GrpcFailureClass, SharedClassifier};
use tower_http::trace::{MakeSpan, OnEos, OnFailure, OnResponse, TraceLayer};
use tracing::Span;
use tracing::field::Empty;

#[cfg(test)]
mod test;

const GRPC_STATUS: &str = "grpc-status";

/// `(service, method)` of a gRPC request path, `/<service>/<method>`.
fn rpc_names(path: &str) -> (&str, &str) {
    let path = path.trim_start_matches('/');
    path.split_once('/').unwrap_or((path, ""))
}

/// The server span of each call, `rpc.server`: a child of the caller's
/// `traceparent` when it sends one.
#[derive(Debug, Clone, Copy, Default)]
pub struct ServerSpan;

impl<Body> MakeSpan<Body> for ServerSpan {
    fn make_span(&mut self, request: &http::Request<Body>) -> Span {
        let (service, method) = rpc_names(request.uri().path());
        let span = tracing::info_span!(
            "rpc.server",
            otel.name = format!("{service}/{method}"),
            otel.kind = "server",
            otel.status_code = Empty,
            rpc.system = "grpc",
            rpc.service = service,
            rpc.method = method,
            rpc.grpc.status_code = Empty,
            rpc.caller = Empty,
        );
        if let Some(peer) = request.extensions().get::<crate::server::PeerIdentity>() {
            span.record("rpc.caller", peer.as_str());
        }
        macro_tower_layers::adopt_remote_parent(&span, request.headers());
        span
    }
}

/// Codes that mark a server span as an error (the OpenTelemetry RPC
/// conventions): a caller's mistake (`NOT_FOUND`, `INVALID_ARGUMENT`, ...) is
/// not the server's error.
fn is_server_error(code: tonic::Code) -> bool {
    matches!(
        code,
        tonic::Code::Unknown
            | tonic::Code::DeadlineExceeded
            | tonic::Code::Unimplemented
            | tonic::Code::Internal
            | tonic::Code::Unavailable
            | tonic::Code::DataLoss
    )
}

/// Records the call's status on its span: from the headers of a
/// trailers-only answer (every error answered before a body), or from the
/// trailers that end a body.
#[derive(Debug, Clone, Copy, Default)]
pub struct RecordStatus;

fn record_status(headers: &HeaderMap, span: &Span) {
    let Some(code) = headers
        .get(GRPC_STATUS)
        .map(|value| tonic::Code::from_bytes(value.as_bytes()))
    else {
        return;
    };
    span.record("rpc.grpc.status_code", code as i32);
    if is_server_error(code) {
        span.record("otel.status_code", "ERROR");
    }
}

impl<Body> OnResponse<Body> for RecordStatus {
    fn on_response(self, response: &http::Response<Body>, _latency: Duration, span: &Span) {
        record_status(response.headers(), span);
    }
}

impl OnEos for RecordStatus {
    fn on_eos(self, trailers: Option<&HeaderMap>, _stream_duration: Duration, span: &Span) {
        if let Some(trailers) = trailers {
            record_status(trailers, span);
        }
    }
}

/// A failure needs no log line of its own (services log their internal
/// errors with the cause). An answered status is on the span already; a
/// call whose body failed before its trailers has none, so its span is
/// marked an error here.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoFailureLog;

impl OnFailure<GrpcFailureClass> for NoFailureLog {
    fn on_failure(&mut self, failure: GrpcFailureClass, _latency: Duration, span: &Span) {
        if let GrpcFailureClass::Error(_) = failure {
            span.record("otel.status_code", "ERROR");
        }
    }
}

/// The server's tracing layer.
pub type ServerTraceLayer = TraceLayer<
    SharedClassifier<GrpcErrorsAsFailures>,
    ServerSpan,
    (),
    RecordStatus,
    (),
    RecordStatus,
    NoFailureLog,
>;

/// The server's tracing layer: a [`ServerSpan`] per call, its status
/// recorded by [`RecordStatus`].
pub fn server_layer() -> ServerTraceLayer {
    TraceLayer::new_for_grpc()
        .make_span_with(ServerSpan)
        .on_request(())
        .on_response(RecordStatus)
        .on_body_chunk(())
        .on_eos(RecordStatus)
        .on_failure(NoFailureLog)
}

/// The client span of one call, `rpc.client`.
pub fn client_span(service: &'static str, method: &'static str) -> Span {
    tracing::info_span!(
        "rpc.client",
        otel.name = format!("{service}/{method}"),
        otel.kind = "client",
        otel.status_code = Empty,
        rpc.system = "grpc",
        rpc.service = service,
        rpc.method = method,
        rpc.grpc.status_code = Empty,
        rpc.attempts = Empty,
    )
}

/// Records how a client call ended on its [`client_span`].
pub fn record_client_status(span: &Span, code: tonic::Code) {
    span.record("rpc.grpc.status_code", code as i32);
    if code != tonic::Code::Ok {
        span.record("otel.status_code", "ERROR");
    }
}

/// A client middleware that writes the current span's W3C trace context
/// into every request (tonic's interceptors see only gRPC metadata, not
/// the `http::HeaderMap` the propagator writes to).
#[derive(Debug, Clone)]
pub struct InjectTraceContext<Inner> {
    inner: Inner,
}

impl<Inner> InjectTraceContext<Inner> {
    /// Over `inner`.
    pub fn new(inner: Inner) -> Self {
        Self { inner }
    }
}

impl<Inner, Body> tower::Service<http::Request<Body>> for InjectTraceContext<Inner>
where
    Inner: tower::Service<http::Request<Body>>,
{
    type Response = Inner::Response;
    type Error = Inner::Error;
    type Future = Inner::Future;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(context)
    }

    fn call(&mut self, mut request: http::Request<Body>) -> Self::Future {
        macro_tower_layers::inject_trace_headers(request.headers_mut());
        self.inner.call(request)
    }
}
