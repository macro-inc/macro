//! A span per Stripe API call.

use std::future::Future;

use tracing::Instrument;

/// The span of one Stripe API call, named `stripe.<object>.<verb>` with the
/// object's id as a field; [`traced`] marks it as an error when the call
/// fails. Never record an idempotency key or a request body.
macro_rules! stripe_span {
    ($name:literal $(, $($field:tt)*)?) => {
        tracing::info_span!(
            $name,
            otel.kind = "client",
            otel.status_code = tracing::field::Empty,
            error.type = tracing::field::Empty,
            $($($field)*)?
        )
    };
}
pub(super) use stripe_span;

/// Run one Stripe call inside its [`stripe_span!`] span, marked as an
/// error when it fails.
pub(super) async fn traced<Answer>(
    span: tracing::Span,
    call: impl Future<Output = Result<Answer, stripe::StripeError>>,
) -> Result<Answer, stripe::StripeError> {
    let answer = call.instrument(span.clone()).await;
    if let Err(error) = &answer {
        span.record("otel.status_code", "ERROR");
        span.record("error.type", stripe_error_type(error));
    }
    answer
}

/// A short, content-free name for a Stripe failure.
fn stripe_error_type(error: &stripe::StripeError) -> &'static str {
    match error {
        stripe::StripeError::Stripe(request) => match request.http_status {
            402 => "payment_required",
            409 => "conflict",
            429 => "rate_limited",
            status if status >= 500 => "server_error",
            _ => "request_error",
        },
        stripe::StripeError::Timeout => "timeout",
        stripe::StripeError::ClientError(_) => "client_error",
        stripe::StripeError::QueryStringSerialize(_) | stripe::StripeError::JSONSerialize(_) => {
            "serialization_error"
        }
        stripe::StripeError::UnsupportedVersion => "unsupported_version",
    }
}
