---
name: pattern-metered-gateway
description: "How Macro calls a paid upstream (a model provider, search, speech, captcha) on a user's or agent's behalf, and admits, meters, records and traces it. Load before adding or changing a provider gateway, a paid in-process provider call, usage recording or pricing ids."
---

# Metered gateway pattern

Every call Macro pays for on someone's behalf does the same six things:
1. checks who calls and whether they may spend (admission);
2. swaps in Macro's provider key;
3. forwards or streams the answer;
4. reads the provider's usage;
5. picks a pricing id;
6. records usage so `ai_billing` can settle it.

Today each gateway does this its own way. Copy the one that does all six with every failure
path metered, and never invent a refusal, price or margin locally.

## Role model

- **`crates/ai/teammates/brain_gateway`** (OpenAI Responses + Gemini for agent teammates) is the model to copy.
  It has hexagonal layers, closed models, a request policy and a typed rejection per wire
  dialect. The provider call runs on the host's `TaskTracker`, so a caller hang-up still drains
  and bills. Usage is parsed and priced by `crates/ai/primitives/agent_loop` (`PassthroughUsage`, `price_call`),
  not by hand.
- **Don't copy**:
  - `agent_harness_service`'s `anthropic_gateway`: it has no request policy, its pump runs on a
    bare `tokio::spawn`, and a cancel before the response head is unbilled.
  - The `fireworks_gateway` pump borrowed from it.
  - Hand-built `UsageMeter`/`Rejection` copies in the speech and captcha gateways.
- **Target**: `metering_core` (a pure machine for admit, meter and price) plus `metered_gateway`
  (the shell). Not built yet.

## How we do it

- **Layout**:
  - `inbound/axum_router.rs` reads the bearer key and headers.
  - `core/src/service.rs` runs authorize → `request::check` → forward → meter.
  - `outbound/<provider>.rs` implements `ProviderWire`.
- **Admission**:
  - Go through the host's `BrainCallers` (`BrainAccess`: key, hold, rollout, then
    `ai_billing::AiAdmissionService::admit`).
  - Never call billing yourself, and never turn a refusal into ad hoc text.
  - First-party routes keep `AiAdmissionError`'s 402/503 + `code` (`ai_billing::inbound::admission`).
- **Request policy** (`core/src/request.rs`): close the model list (`BrainModel`) and refuse
  anything that reaches state on Macro's shared account, or bills outside the token meter
  (stored responses, file ids, hosted tools, non-default tiers).
- **Keys and URLs**:
  - Upstream keys come from `MacroConfig` as sensitive headers.
  - The caller's headers never go upstream.
  - Prefer a `service_urls` type for the base URL.
- **Streaming**:
  - Run the whole answer on the host's tracker.
  - Bound the caller stall and the upstream idle time.
  - Drain after a hang-up for usage (`core/src/stream.rs`).
- **Metering**:
  - Parse usage with `crates/ai/primitives/agent_loop`'s parsers and pick the id with `price_call`
    (`model:tier[:long]`).
  - Record once through `ai_usage::UsageRecorder` with `AiFeature` and the payer.
  - A tracking-journal row may observe the call, but it never bills.
- **Prices**: data in `ai_pricing`, read at record time. Gateways hold ids, never dollars.
- **Margin**: the overage markup is applied by `ai_billing` to the period's cumulative cost,
  never per call.

## Rules

- `.agents/rules/rust/architecture.md` (hexagonal layers) and ast-grep `rust-no-infra-in-domain`,
  `rust-no-transport-in-domain`, `rust-domain-no-adapter-imports`.
- `.agents/rules/config-and-service-urls.md` (CS-14 config, typed service URLs).
- `.agents/rules/observability.md`, and CS-55 in `rust/code.md` for `gen_ai.*` spans.
- Skills: `pattern-hex`, `pattern-config`, `pattern-http`, `pattern-observability`,
  `pattern-testing`, `pattern-pure-machine`.
- Crate docs: `crates/ai/teammates/brain_gateway/AGENTS.md`, `crates/billing/ai_usage/AGENTS.md`,
  `crates/billing/ai_billing/AGENTS.md`.

## Gotchas

- **Missing usage is not "free".** #12924 billed a Tavily answer with no `usage` as nothing.
  Floor it, or log and journal an explicit unmetered outcome. Never skip the record silently.
- **Record before you validate.** Once the provider has answered, a decode or semantic error
  must not drop the usage.
- **Every pricing id you can emit needs an `ai_pricing` row.** A missing row is stored with a
  NULL price and billed at `ai_billing`'s Opus 5 fallback.
- **`ai_usage` rows have no idempotency key**, and the recorder is fire-and-forget. Don't retry
  a record durably yourself: it would double count.
- **Admission is a snapshot, not a reservation.** Concurrent calls can all pass at the edge of
  the allowance.
- **Clients key on status, `error.type`, `Retry-After` and 402 + `code`**, never on message text.
  Never write "spending limit" or "credit balance is too low" in a refusal:
  `genai_telemetry`'s provider classifiers page on those phrases.
- **No `traceparent` goes to a vendor** unless the vendor is ours to trace (speech is the one
  exception today).

## Test

- `cargo test -p 'brain_gateway_*'` is the template. Its `axum_router/test.rs` covers:
  - stream billing;
  - hang-up mid-stream and before the answer, still billed;
  - a broken stream journaled;
  - refusal shapes per dialect;
  - an unpriced tier journaled, not billed.
- `request/test.rs` covers the policy matrix.
- For a new provider, add fixtures for:
  - zero or placeholder usage events;
  - a missing usage block;
  - an error event after a 200;
  - tier and long-context boundaries.

  Assert the exact `UsageEvent` the fake recorder receives, or its absence.
