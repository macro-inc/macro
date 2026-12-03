# cognition

## What it is

Shared AI generation and named yes/no decisions, exposed as a typed internal
client and optional tool adapters. The public SDK calls the ordinary cognition
HTTP endpoints directly; this crate does not register tools into a runtime.

## Start here

- `core/src/lib.rs`: authenticated-user port, model identifier and request bounds;
  re-exports Jev's `decide_in_batches` for callers asking more than 32
  questions. `RoutingRequest` (latest and previous user message) builds the
  clipped decision input skill and SDK doc routing both send.
- `outbound/src/lib.rs`: pooled HTTP adapter to the cognition service.
- `inbound/src/toolset.rs`: optional `GenerateObject` and `Decide` adapters.

## Scope

- Owns: bounded client requests, sanitized response mapping and tool contracts.
- Not here: provider execution, model access and generation metering →
  `services/agent_harness_service`; decision admission and classification →
  `crates/ai/jev_classifier`.

## Boundaries

- Depends on Jev's shared decision types and Macro authenticated user identity.
- Composition roots supply the trusted service URL, internal credential and
  default model. Callers cannot select another user through tool inputs.

## Checks

- `cargo test -p cognition_core -p cognition_inbound -p cognition_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- No redirects or automatic retries: repeated requests can incur provider usage.
- Cancellation can stop waiting after provider work has begun; the remote
  service retains its metering responsibility.
- AI operations consume supplied text only; they do not read or edit documents.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`.
- Skill: `cloud-storage-hexagonal-architecture`.
