//! CLI tracing subscriber routed strictly to stderr.

use tracing::Subscriber;
use tracing_subscriber::{EnvFilter, Layer as _, fmt::MakeWriter, layer::SubscriberExt as _};

/// Build a `tracing` subscriber that writes diagnostics to `diagnostics` (stderr in production).
pub fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_target(false)
            .with_filter(operator_filter),
    )
}

/// Build the default `RUST_LOG` filter (INFO floor when `RUST_LOG` is unset).
pub fn default_env_filter() -> EnvFilter {
    EnvFilter::builder()
        .with_default_directive(tracing::Level::INFO.into())
        .from_env_lossy()
}
