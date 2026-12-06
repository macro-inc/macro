# crates/platform

Service plumbing every backend binary shares: configuration and env vars (`macro_config`, `macro_env_var`), queue names, startup and tracing (`macro_entrypoint`, `genai_telemetry`), HTTP middleware and auth extraction, Kafka events and user events, rate limiting, single-flight coalescing and feature flags. No product logic lives here.

Layer: `platform` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Subgroups: [`http`](http/AGENTS.md), [`config`](config/AGENTS.md), [`auth`](auth/AGENTS.md),
[`events`](events/AGENTS.md), [`db`](db/AGENTS.md) and [`telemetry`](telemetry/AGENTS.md); each lists its
crates. At the top level: [`macro_entrypoint`](macro_entrypoint/AGENTS.md),
[`serde_utils`](serde_utils/AGENTS.md) and [`test_visibility`](test_visibility/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
