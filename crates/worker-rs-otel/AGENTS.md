# worker-rs-otel

OpenTelemetry tracing for Cloudflare Workers built with `worker-rs` (used by
`services/sync_service`). OTLP transport, buffering and flush are hand-rolled
because wasm Workers can't use the regular `opentelemetry-otlp` exporter; the
wire types are the real `opentelemetry-proto` ones.

## Gotchas

- `getrandom`'s `wasm_js` feature must stay enabled: wasm Workers have no OS
  randomness source otherwise.
- Buffers are thread-local and capped (`MAX_BUFFERED_SPANS` /
  `MAX_BUFFERED_LOGS` = 512); an invocation past that silently drops the
  overflow.
- Export is gated by the `OTEL_EXPORTER_OTLP_ENDPOINT` and `ENVIRONMENT` vars.
