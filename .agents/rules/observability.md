---
description: "New or changed flows ship their tracing: one correlated trace, spans at boundaries, timing, and searchable IDs."
alwaysApply: true
---

# Observability

Every new or changed flow is debuggable from its trace alone: one trace from the
user's action through every service, with the timing and IDs that say what
happened and where the time went. Instrument new flows and hot paths in the
same change, frontend and backend; a gap is a defect, like a missing test. The
`instrumentation` skill covers the reference flows and each runtime's APIs.

## Correlate across hops

- Propagate W3C trace context on every hop (`macro_tower_layers` inbound,
  `inject_trace_headers` for outbound Rust HTTP, `kafka_util`,
  `genai_telemetry::propagation` for agent and ACP messages). A new transport
  injects on send and extracts on receive; a hop that can't carry context
  records the upstream trace id as a span field.
- Rust: set an extracted parent on a span built by hand before it is entered,
  read (`.context()`), or given a child, then `.instrument(span)`. On a started
  span (`Span::current()` in `#[tracing::instrument]`) `set_parent` fails and
  starts a new trace.
- Web and Cloudflare Workers use only the `@macro-inc/observability`
  `Telemetry` facade (ast-grep `ts/tsx-observability-facade`).
- Browser context doesn't survive an `await`: keep the parent span (or a
  `Telemetry.captureContext()` taken before auth or scheduling yields) and pass
  it explicitly, e.g. in mutation variables, never in the request payload.
  Don't restore global async patches.
- Web view loads and in-view interactions use `@app/observability/flow`
  (`TraceFlow`, `usePending`, `useFlow().task`, `beginInteraction`), never a
  hand-rolled root span.

## Spans, timing, and logs

- Span where a trace would go dark (queue and Kafka consumers, cross-service
  calls, background jobs, multi-step operations), not trivial helpers or HTTP
  handlers. Name spans for the operation (`calendar.sync_account`).
- Record the IDs you search by and sizes as fields. Never record prompts,
  message content, tokens, secrets, or personal data. `#[tracing::instrument]`
  records unskipped arguments by `Debug`, and a `MacroUserId` is an email: skip
  it or use `skip_all` with explicit `fields` (ast-grep `rust-auth-span-no-email`
  guards the authentication service, `rust-agent-harness-no-user-id-in-telemetry`
  the agent harness).
- A background loop opens one span per round, never one around the loop.
- Work that outlives the request links to or parents on the span that started
  it; DataLoader batches spawn with `tokio::spawn(batch.in_current_span())`
  (ast-grep `rust-dataloader-batch-in-request-span`).
- Each phase a reader would ask about (queueing, each external call) gets a
  child span; record the outcome (error, retries, cache hit) on the span.
- A Rust field recorded later starts as `tracing::field::Empty` and is recorded
  once (ast-grep `rust-span-field-recorded-once`).
- Log structured events inside spans. A web error with a known cause
  carries it as an attribute (`AttributedError`). Rust: CS-22 in
  [`rust/code.md`](rust/code.md); GenAI spans: CS-55.

Check: the changed flow's local trace in Tempo (`live-debug` skill) is one
connected trace, shows phase durations, and is found by the entity ID.
