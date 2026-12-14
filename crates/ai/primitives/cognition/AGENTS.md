# cognition

Shared AI generation and named yes/no decisions as a typed internal client
(`src/outbound.rs`) and optional `GenerateObject` / `Decide` tool adapters
(`inbound/src/toolset.rs`); it registers no tools into a runtime. Provider
execution and metering live in `services/agent_harness_service`, decision
classification in `crates/ai/primitives/jev_classifier`, whose `decide_in_batches` it re-exports for
more than 32 questions. `RoutingRequest` builds the clipped decision input that
skill and SDK doc routing both send. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p cognition_core -p cognition_inbound -p cognition_outbound`

## Gotchas

- Composition roots supply the service URL, internal credential and default
  model; callers cannot select another user through tool inputs.
- No redirects or automatic retries: repeated requests can incur provider usage.
- Cancellation can stop waiting after provider work has begun; the remote
  service retains its metering responsibility.
- AI operations consume supplied text only; they do not read or edit documents.
