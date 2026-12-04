# genai_telemetry

Adds the `gen_ai.*` content and tool-definition attributes Datadog LLM
Observability needs on top of the spans `rig` opens (`tracing` can't add fields
to another crate's spans; see the `src/lib.rs` doc). Also owns
`provider_account`, the classifier and `ai provider account unavailable` log
for suspended or out-of-credit provider accounts, which
`infra/stacks/monitoring/monitors/ai-providers.ts` reads.

## Gotchas

- Capture follows `OTEL_INSTRUMENTATION_GENAI_CAPTURE_MESSAGE_CONTENT`;
  `ContentPolicy`/`Limits` (`src/content.rs`) bound it so a long
  conversation doesn't re-send itself on every span. `modelMedia` envelopes
  replace PNG data with byte counts and source before capture, nested tool
  results included; inline pixels are never captured.
- `withhold_content(work)` runs work under the disabled policy whatever the
  switch says. It is a task-local: `agent`'s `GenAiContext` checks the scope
  at each record, so a context built before the scope withholds too. A task
  spawned from withheld work carries it with
  `withhold_content_if(content_withheld(), fut)`; a session's projector runs in
  its own task and follows the prompt's `withhold_content` marker instead.
- Inside the scope, error events name only the failure kind, since a tool's
  error or serde's refusal can quote the call: `ai_toolset`'s `log_failure`,
  `agent`'s `log_tool_error`, `mcp_toolset`'s `call_tool` and the harness's
  `invalid_arguments` check `content_withheld()` first. A new error log on
  that path must too.
- `propagation::inject_mcp`/`set_parent_from_mcp` carry W3C context in an MCP
  request's `_meta` (SEP-414 `traceparent`/`tracestate`). A request sent inside
  `withhold_content` also carries `macro.dev/withhold-content`, and the server
  runs the tool in the scope when `mcp_withholds_content` says so: a caller can
  only ask for less on traces.
- `propagation::link` connects delayed outbox delivery to each producer's span
  without replacing the delivery worker's own parent.
