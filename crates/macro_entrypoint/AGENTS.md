# macro_entrypoint

## What it is

Belongs to shared infrastructure: standardized binary initialization —
tracing/logging/OTel setup and graceful shutdown — used as the first thing
nearly every Rust service's `main.rs` calls.

## Start here

- `src/lib.rs`: `MacroEntrypoint::init` — builds the tracing subscriber stack
  per `Environment` (local / develop / production), returning
  `InitializedEntrypoint` as proof of initialization; call `.shutdown()`
  before exit to flush OTel. Serverless handlers retain it and await
  `.force_flush()` after invocation spans close, without shutting down warm
  providers. The caller must bound flush time and preserve its operation result.
- `src/datadog_fmt.rs`: JSON log format injecting `dd.trace_id`/`dd.span_id`
  (Datadog) and `otel.trace_id`/`otel.span_id` (W3C hex, which Grafana's ingest links)
  for prod/develop trace-log correlation.
- `src/grafana.rs`: a second, best-effort span exporter that mirrors spans to
  Grafana where `GRAFANA_OTLP_ENDPOINT` is set (ECS tasks with the Alloy sidecar)
  without affecting the primary (Datadog) exporter.
- `src/trace_context.rs`: the global W3C propagator. It reads a version-00
  `traceparent` with Trace Context Level 2's random flag (`-03`, what
  `otel-cf-workers` sends from Cloudflare Workers) for its sampled bit;
  `opentelemetry_sdk`'s own propagator refuses it, so each Worker request
  started a trace of its own. A version-00 header not shaped exactly as
  version 00 requires (32, 16 and 2 lowercase hex digits between its
  separators) is refused outright: the SDK parses each field leniently and
  reads flags `+1`, `1` and `001` as sampled.
- `src/shutdown.rs`: `shutdown_signal` — the standard graceful-shutdown
  future every service awaits on.

## Scope

- Owns: the tracing/logging/OTel subscriber setup and graceful shutdown
  signal shared by every service's composition root.
- Not here: per-service span content or business instrumentation — this
  crate only wires the pipeline.

## Boundaries

- Depends on: `macro_env`, `macro_env_var`, `rootcause`/`rootcause-tracing`.
- Used by: nearly every service in `services/` plus a few crates with their
  own binaries (`documents`, `entity_access`, `memory`, `opensearch_client`,
  `task_dedup`, `teams`).

## Checks

- `cargo test -p macro_entrypoint` (`SQLX_OFFLINE` unset).

## Gotchas

- `RUST_LOG` is read through `macro_env_var`'s `APP_SECRETS_JSON`-first
  convention, not `EnvFilter::from_default_env` directly — a bare
  `std::env::var("RUST_LOG")` fallback would silently diverge from this.
- An absent/empty `RUST_LOG` still gets an INFO floor (`rust_log_builder`);
  this is intentional so a misconfigured service logs quietly rather than
  not at all while still emitting spans.
- Local OTLP export is opt-in (`OTEL_EXPORTER_OTLP_ENDPOINT` must be set);
  xtask sets it only for trace-enabled local runs.
- Prod/develop export logs as JSON on stdout for Datadog, not via OTLP — only
  spans and metrics go through OTLP there.
- `init` installs the global OTLP meter provider (60-second export) wherever it
  exports spans, so services record metrics through
  `opentelemetry::global::meter`. Keep metric attributes low-cardinality: never
  a per-entity id.
- The OTel resource starts from `Resource::builder()`, whose env detector
  reads `OTEL_RESOURCE_ATTRIBUTES` from the process environment. ECS task
  definitions set `service.version` there from the image digest
  (`imageVersion` in `infra/packages/resources`); Datadog reads it as the
  `version` tag that marks deploys. Keep that builder (not `builder_empty`).
- Dependency diagnostics are filtered once, globally, before every sink:
  `suppress_dependency_logs` drops a target, `quiet_dependency_debug_logs`
  drops its debug and trace events, and `drop_dependency_callsites` drops
  single log statements by target, level, file and line (a dependency's error
  for how a request normally ends, or a statement printing content). Filter
  by callsite only: a veto by an event's fields (`event_enabled`) leaves
  `tracing-subscriber` 0.3's per-sink filter state behind, which aborts a
  debug build and loses the next event in release.

## Related

- Skill: `new-service` · Docs: `docs/guides/new-service.md`

OTLP-enabled entrypoints also install the global tracer provider (for spans
built with the OpenTelemetry API, such as `hosted_runtimes` setup waits with
recorded timestamps) and a global meter provider on the same
collector endpoint; `shutdown` flushes it with the trace and log providers.
