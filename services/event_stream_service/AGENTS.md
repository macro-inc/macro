# event_stream_service

Composition root for `crates/platform/events/event_stream` (the live SSE
streams and their ungrouped Kafka consumer) and the webhook ingestion
consumer of `crates/integrations/webhook`, which also matches MCP Events
subscriptions. Logic lives in those crates; how streams work is
`docs/architecture/event-streams.md`.

## Gotchas

- Clients reach it on the storage service's paths: the gateway rule
  (`EVENT_STREAM_SERVICE`, before `/dss/*`) and the local proxy
  (`EVENT_STREAM_ROUTES`) send `/dss/events/*` and
  `/dss/webhook/events/stream` here unchanged, so the router is mounted at `/`
  and `/dss`. The paths stay in DSS's OpenAPI document, which the SDK reads.
- Every task reads every public topic: keep the task count small and don't
  add auto-scaling. Webhook ingestion is one consumer group across tasks.
- Ingestion only enqueues on the webhook event queue; DSS's worker delivers.
- Shutdown cancels the consumers and closes every open stream, repeatedly
  until the HTTP server drains: it cannot drain while a stream is open.
- No `/{version}` paths (DSS's `/dss/v1/...` form): no client streams on them.

## Checks

- `cargo build -p event_stream_service`; stream and ingestion tests live in
  their crates (`crates/platform/events/event_stream/AGENTS.md`).
