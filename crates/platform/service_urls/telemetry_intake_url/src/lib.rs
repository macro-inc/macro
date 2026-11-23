#![deny(missing_docs)]

//! The telemetry intake URL for clients outside the service network.

service_url::service_url! {
    /// OTLP/HTTP intake base for telemetry from outside Macro's network
    /// (Macro computers, desktop): the analytics proxy, which adds the
    /// Datadog key. Append `/v1/traces`. Locally, the OTLP collector.
    pub struct TelemetryIntakeUrl {
        local: "http://localhost:4318",
        dev: "https://macro-prox-dev.macroverse.workers.dev/i/otlp",
        prod: "https://macro-prox-prod.macroverse.workers.dev/i/otlp",
    }
}
