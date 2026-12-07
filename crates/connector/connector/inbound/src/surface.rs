//! `connector.surface` on the request span: `private` (the private API) or
//! `public` (the hosted pages, callback and CIMD documents), so APM can tell
//! the two listeners' requests apart. `macro_tower_layers` makes the span and
//! declares its fields, so the attribute goes on through OpenTelemetry.

#[cfg(test)]
mod test;

use axum::extract::Request;
use tracing_opentelemetry::OpenTelemetrySpanExt;

/// The request span's attribute naming the router.
pub(crate) const SURFACE_ATTRIBUTE: &str = "connector.surface";

/// Marks the current (request) span as the private API's. A layer inside
/// the tracing layer, so the request span is current.
pub(crate) async fn private(request: Request) -> Request {
    mark("private");
    request
}

/// Marks the current (request) span as the public router's.
pub(crate) async fn public(request: Request) -> Request {
    mark("public");
    request
}

fn mark(surface: &'static str) {
    tracing::Span::current().set_attribute(SURFACE_ATTRIBUTE, surface);
}
