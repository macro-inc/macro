use std::sync::{Arc, Mutex};
use std::time::Duration;

use pretty_assertions::assert_eq;
use tower_http::classify::GrpcFailureClass;
use tower_http::trace::OnFailure;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

use super::{NoFailureLog, ServerSpan};

/// Keeps every `otel.status_code` recorded on a span.
#[derive(Clone, Default)]
struct StatusCodes(Arc<Mutex<Vec<String>>>);

impl Visit for StatusCodes {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "otel.status_code" {
            self.0.lock().unwrap().push(value.to_owned());
        }
    }

    fn record_debug(&mut self, _field: &Field, _value: &dyn std::fmt::Debug) {}
}

impl Subscriber for StatusCodes {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _span: &Id, values: &Record<'_>) {
        values.record(&mut self.clone());
    }

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, _event: &Event<'_>) {}

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

/// The `otel.status_code`s recorded on a server span given `failure`.
fn status_codes_after(failure: GrpcFailureClass) -> Vec<String> {
    let codes = StatusCodes::default();
    tracing::subscriber::with_default(codes.clone(), || {
        let request = http::Request::builder()
            .uri("/plain.v1.Plain/Get")
            .body(())
            .unwrap();
        let span = tower_http::trace::MakeSpan::make_span(&mut ServerSpan, &request);
        NoFailureLog.on_failure(failure, Duration::ZERO, &span);
    });
    codes.0.lock().unwrap().clone()
}

#[test]
fn a_body_that_fails_before_its_trailers_marks_the_span_an_error() {
    assert_eq!(
        status_codes_after(GrpcFailureClass::Error("connection reset".to_owned())),
        ["ERROR"]
    );
}

#[test]
fn an_answered_status_is_left_to_the_status_recorder() {
    let not_found = std::num::NonZeroI32::new(tonic::Code::NotFound as i32).unwrap();

    assert_eq!(
        status_codes_after(GrpcFailureClass::Code(not_found)),
        Vec::<String>::new()
    );
}
