//! Stderr-only tracing subscriber scoped strictly to `notification_sandbox`.

use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _,
    filter::filter_fn,
    fmt::{MakeWriter, format::FmtSpan},
    layer::SubscriberExt as _,
};

/// Build a stderr tracing subscriber restricted to `notification_sandbox` targets.
///
/// Filtering targets independently of `RUST_LOG` ensures transport crates (`sqlx`,
/// `redis`, `aws-sdk-*`) cannot emit raw credentials or payloads even under `RUST_LOG=trace`.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "notification_sandbox" || target.starts_with("notification_sandbox::")
    });
    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
