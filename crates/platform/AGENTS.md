# crates/platform

Service plumbing every backend binary shares: configuration and env vars (`macro_config`, `macro_env_var`), queue names, startup and tracing (`macro_entrypoint`, `genai_telemetry`), HTTP middleware and auth extraction, Kafka events and user events, rate limiting, single-flight coalescing and feature flags. No product logic lives here.

Layer: `platform` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`agent_correlation`](agent_correlation/AGENTS.md), [`egress_guard`](egress_guard/AGENTS.md), [`feature_flags`](feature_flags/AGENTS.md), [`genai_telemetry`](genai_telemetry/AGENTS.md), [`kafka_util`](kafka_util/AGENTS.md), [`macro_auth`](macro_auth/AGENTS.md), [`macro_authorization`](macro_authorization/AGENTS.md), [`macro_entrypoint`](macro_entrypoint/AGENTS.md), [`macro_event_broker`](macro_event_broker/AGENTS.md), [`macro_middleware`](macro_middleware/AGENTS.md), [`pinned_tls`](pinned_tls/AGENTS.md), [`rate_limit`](rate_limit/AGENTS.md), [`pg_conflict_retry`](pg_conflict_retry/AGENTS.md), [`secret_masking`](secret_masking/AGENTS.md), [`single_flight`](single_flight/AGENTS.md), [`stream`](stream/AGENTS.md), [`test_visibility`](test_visibility/AGENTS.md), [`upstream_error`](upstream_error/AGENTS.md), [`user_events`](user_events/AGENTS.md), [`worker_rs_otel`](worker_rs_otel/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
