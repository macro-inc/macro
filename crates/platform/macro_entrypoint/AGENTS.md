# macro_entrypoint

`MacroEntrypoint::init` (`src/lib.rs`), the first call in nearly every Rust
service's `main.rs`: tracing, logging and OTel setup per `Environment`, plus the
graceful `shutdown_signal` (`src/shutdown.rs`). Per-service spans live in each
service.

## Checks

- `cargo test -p macro_entrypoint` (`SQLX_OFFLINE` unset).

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
- `WithholdModelOutput` (`src/model_output.rs`) wraps every stack: rig's
  Gemini/OpenAI parse-failure errors, which attach the model's answer, reach the
  sinks only as a content-free warning in the same span (target
  `macro_entrypoint::model_output`, not `rig_core`). `agent_loop` tests it
  against real rig.
