# macro_entrypoint

`MacroEntrypoint::init` (`src/lib.rs`), the first call in nearly every Rust
service's `main.rs`: tracing, logging and OTel setup per `Environment`, plus the
graceful `shutdown_signal` (`src/shutdown.rs`). Per-service spans live in each
service.

## Checks

- `just rust-test -p macro_entrypoint`.

## Gotchas

- Call `.shutdown()` on the returned `InitializedEntrypoint` before exit to
  flush OTel. Serverless handlers keep it and await `.force_flush()` after each
  invocation's spans close, never shutting down warm providers; the caller bounds
  the flush and keeps its own result.
- `RUST_LOG` is read through `macro_env_var` (`APP_SECRETS_JSON` first), never
  `EnvFilter::from_default_env`; an absent or empty value still gets an INFO
  floor (`rust_log_builder`).
- Local OTLP export is opt-in (`OTEL_EXPORTER_OTLP_ENDPOINT`); xtask sets it only
  for trace-enabled local runs.
- Prod and develop log JSON to stdout for Datadog (`src/datadog_fmt.rs` adds
  `dd.*` ids and W3C hex `otel.trace_id`/`otel.span_id`, which Grafana links);
  only spans and metrics go over OTLP there.
- `src/trace_context.rs` is the global W3C propagator: it reads a version-00
  `traceparent` with Level 2's random flag (`-03`, from Cloudflare Workers),
  which the SDK's refuses, and refuses fields not exactly 32/16/2 lowercase hex.
- `src/grafana.rs` mirrors spans, best effort, where `GRAFANA_OTLP_ENDPOINT` is
  set (ECS tasks with the Alloy sidecar), never affecting the Datadog exporter.
- OTLP-enabled `init` also installs the global tracer and meter providers
  (60-second metric export), so services record metrics through
  `opentelemetry::global::meter`. Keep metric attributes low-cardinality: never
  a per-entity id.
- The OTel resource starts from `Resource::builder()`, whose env detector reads
  `OTEL_RESOURCE_ATTRIBUTES`: ECS sets `service.version` there from the image
  digest, which Datadog reads as the `version` tag marking deploys. Never switch
  to `builder_empty`.
- Dependency diagnostics are filtered in every sink's filter
  (`dependency_filter.and(..)`): `suppress_dependency_logs` (a target),
  `quiet_dependency_debug_logs` (its debug and trace) and
  `drop_dependency_callsites` (one statement by target, level, file and line).
  Never add a filter as a layer of its own: an unfiltered layer enables every
  callsite, so `enabled!(TRACE)` holds at `RUST_LOG=info`. Filter by callsite
  only: an `event_enabled` veto leaves `tracing-subscriber` 0.3's per-sink
  filter state behind, which aborts a debug build and loses the next event in
  release.
- `log` records go through `LogBridge` (`init_with_log_bridge`), never
  `SubscriberInitExt::init`'s bare `LogTracer`: its `log::log_enabled!` answer
  (sqlx asks per query) leaves that state behind and hides the next span.
