# crates/platform

## What it is

Service plumbing every backend binary shares: configuration and env vars (`macro_config`, `macro_env_var`), queue names, startup and tracing (`macro_entrypoint`, `genai_telemetry`), HTTP middleware and auth extraction, Kafka events and user events, rate limiting, single-flight coalescing and feature flags. No product logic lives here.

Layer: `platform` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`agent_correlation`](agent_correlation/AGENTS.md) | Attribution of work to the code-mode invocation (agent session) and/or the routine run that caused it. |
| [`agent_correlation/core`](agent_correlation/core/AGENTS.md) (package `agent_correlation_core`) | Part of `agent_correlation`: the domain: models, ports and services. No I/O. |
| [`agent_correlation/inbound`](agent_correlation/inbound/AGENTS.md) (package `agent_correlation_inbound`) | Part of `agent_correlation`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`agent_correlation/outbound`](agent_correlation/outbound/AGENTS.md) (package `agent_correlation_outbound`) | Part of `agent_correlation`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`broadcast`](broadcast/AGENTS.md) |  |
| [`config/service_urls`](config/service_urls/AGENTS.md) |  |
| [`datastore_env_vars`](datastore_env_vars/AGENTS.md) |  |
| [`decode_jwt`](decode_jwt/AGENTS.md) |  |
| [`egress_guard`](egress_guard/AGENTS.md) |  |
| [`ensure_exists`](ensure_exists/AGENTS.md) |  |
| [`event_access`](event_access/AGENTS.md) |  |
| [`event_stream`](event_stream/AGENTS.md) |  |
| [`event_stream/core`](event_stream/core/) |  |
| [`event_stream/inbound`](event_stream/inbound/) |  |
| [`event_stream/outbound`](event_stream/outbound/) |  |
| [`feature_flags`](feature_flags/AGENTS.md) | Shared infrastructure for cross-feature rollout gating: async flag loading for authenticated Macro users or explicit global service contexts; one load returns a stable … |
| [`feature_flags/core`](feature_flags/core/AGENTS.md) (package `feature_flags_core`) | Part of `feature_flags`: the domain: models, ports and services. No I/O. |
| [`feature_flags/outbound`](feature_flags/outbound/AGENTS.md) (package `feature_flags_outbound`) | Part of `feature_flags`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`genai_telemetry`](genai_telemetry/AGENTS.md) | Supports the agent sessions feature's observability: adds `gen_ai.*` content/tool-definition attributes that Datadog LLM Observability needs on top of the structural … |
| [`ip_extractor`](ip_extractor/AGENTS.md) |  |
| [`kafka_util`](kafka_util/AGENTS.md) | Shared environment-aware Kafka transports: plaintext locally, MSK IAM in hosted environments, with trace propagation and typed grouped/ungrouped consumers. |
| [`macro_auth`](macro_auth/AGENTS.md) | Belongs to shared infrastructure: low-level JWT and internal-credential primitives used across services — decoding Macro API tokens, validating the internal API key, and … |
| [`macro_authorization`](macro_authorization/AGENTS.md) | Belongs to shared infrastructure: transport-independent authorization used by nearly every authenticated service. |
| [`macro_authorization/core`](macro_authorization/core/AGENTS.md) (package `macro_authorization_core`) | Part of `macro_authorization`: the domain: models, ports and services. No I/O. |
| [`macro_authorization/inbound`](macro_authorization/inbound/AGENTS.md) (package `macro_authorization_inbound`) | Part of `macro_authorization`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`macro_authorization/outbound`](macro_authorization/outbound/AGENTS.md) (package `macro_authorization_outbound`) | Part of `macro_authorization`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`macro_axum_utils`](macro_axum_utils/AGENTS.md) |  |
| [`macro_config`](macro_config/AGENTS.md) |  |
| [`macro_config_derive`](macro_config_derive/AGENTS.md) |  |
| [`macro_cors`](macro_cors/AGENTS.md) |  |
| [`macro_entrypoint`](macro_entrypoint/AGENTS.md) | Belongs to shared infrastructure: standardized binary initialization — tracing/logging/OTel setup and graceful shutdown — used as the first thing nearly every Rust … |
| [`macro_env`](macro_env/AGENTS.md) |  |
| [`macro_env_var`](macro_env_var/AGENTS.md) |  |
| [`macro_event_broker`](macro_event_broker/AGENTS.md) | Belongs to shared infrastructure: a Kafka-backed event broker, ports-and-adapters style, giving services a typed publish/consume API over Macro's event topics. |
| [`macro_event_broker/core`](macro_event_broker/core/AGENTS.md) (package `macro_event_broker_core`) | Part of `macro_event_broker`: the domain: models, ports and services. No I/O. |
| [`macro_event_broker/inbound`](macro_event_broker/inbound/AGENTS.md) (package `macro_event_broker_inbound`) | Kafka consumers for typed Macro events. |
| [`macro_event_broker/outbound`](macro_event_broker/outbound/AGENTS.md) (package `macro_event_broker_outbound`) | Part of `macro_event_broker`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`macro_event_topics`](macro_event_topics/AGENTS.md) |  |
| [`macro_middleware`](macro_middleware/AGENTS.md) | Belongs to shared infrastructure: a small grab bag of Axum middleware shared by several services, each piece gated behind its own Cargo feature. |
| [`macro_queues`](macro_queues/AGENTS.md) |  |
| [`macro_tower_layers`](macro_tower_layers/AGENTS.md) |  |
| [`pg_conflict_retry`](pg_conflict_retry/AGENTS.md) | Retries a Postgres transaction the server aborted to break a deadlock or a serialization conflict. |
| [`pinned_tls`](pinned_tls/AGENTS.md) | Macro computers on Firecracker: mTLS between the control plane and each host agent, both with self-signed certificates. |
| [`rate_limit`](rate_limit/AGENTS.md) | Part of shared infrastructure. |
| [`rate_limit/core`](rate_limit/core/AGENTS.md) (package `rate_limit_core`) | Part of `rate_limit`: the domain: models, ports and services. No I/O. |
| [`rate_limit/inbound`](rate_limit/inbound/AGENTS.md) (package `rate_limit_inbound`) | Part of `rate_limit`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`rate_limit/outbound`](rate_limit/outbound/AGENTS.md) (package `rate_limit_outbound`) | Part of `rate_limit`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`readonly_pool`](readonly_pool/AGENTS.md) |  |
| [`remote_env_var`](remote_env_var/AGENTS.md) |  |
| [`secret_masking`](secret_masking/AGENTS.md) | Secrets masked out of text: the one masker for the whole repository, over the `shapes.json` table. |
| [`serde_utils`](serde_utils/AGENTS.md) |  |
| [`single_flight`](single_flight/AGENTS.md) | Shared infrastructure: lets concurrent callers that ask for the same thing share one piece of running work instead of each starting their own. |
| [`stream`](stream/AGENTS.md) | Shared infrastructure — a Redis Streams abstraction (typed append/read/ack over `entity_kind` payloads) for services that want an ordered, consumer-group event log … |
| [`stream/cli`](stream/cli/AGENTS.md) |  |
| [`stream/core`](stream/core/AGENTS.md) (package `stream_core`) | Part of `stream`: the domain: models, ports and services. No I/O. |
| [`stream/outbound`](stream/outbound/AGENTS.md) (package `stream_outbound`) | Part of `stream`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`test_visibility`](test_visibility/AGENTS.md) | Belongs to shared infrastructure: `test_visible!`, which widens a core crate's `pub(crate)` item to `#[doc(hidden)] pub` only for its adapter crates' tests (`test-utils`). |
| [`upstream_error`](upstream_error/AGENTS.md) | Shared classification for failures of third-party services (GitHub, FusionAuth, ...) so they reach clients as 502/503 with a message the user can act on, instead of a … |
| [`user_events`](user_events/AGENTS.md) | Kafka event models for the `macro.users` topic: changes to a user's own profile that other people see, such as a new profile picture. |
| [`worker_rs_otel`](worker_rs_otel/AGENTS.md) | Shared infrastructure for observability — OpenTelemetry tracing support for Cloudflare Workers built with `worker-rs` (used by `services/sync_service`). |

## Recipes

- Add a crate here: create `crates/platform/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
