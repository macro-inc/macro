# brain_gateway

## What it is

Agent teammates' brain gateway for providers other than Anthropic: the harness
routes a teammate brain's model calls through it on Macro credits, billed as the
agent creator's AI usage (`BrainCaller::payer`):
`/brain/openai/v1/responses` and
`/brain/google/v1beta/models/{model}:generateContent|streamGenerateContent`.
`/brain/anthropic` lives in `services/agent_harness_service/src/anthropic_gateway.rs`.

## How it works

`src/inbound/axum_router.rs` reads the bearer key, loop, invocation and wake
headers → `src/domain/service.rs` authorizes the agent (`BrainCallers`), stamps
the call on its wake (`WakeStamps`), holds the body to `src/domain/request.rs`'s
policy, inserts screen notices (`src/domain/notices.rs`), forwards through
`ProviderWire` (`src/outbound/openai.rs`, `src/outbound/google.rs`) and streams
the answer back unchanged while `src/domain/metering.rs` prices its usage.

## Scope

- Owns: the closed model list (`BrainModel`), request policy, notice placement
  per wire format, metering a passed-through answer, refusal shapes.
- Not here: agent keys, rollout and admission →
  `services/agent_harness_service/src/brain_gateways.rs`; notice storage →
  `computer_screen`; usage parsing and pricing →
  `crates/agent/src/model/metering_http/passthrough.rs` and
  `crates/agent/src/model/metering/per_call.rs`.

## Recipes

- Add a model: `BrainModel` (variant, `provider`, `wire_id`) → its
  `ai_pricing` rows → the allowlist message in `src/domain/request/test.rs`.
- Add a provider: `Provider` → `request::Target`/`Operation` and policy →
  `notices::insert` → outbound adapter → router in `src/inbound/` → error shape
  in `axum_router::refusal`.

## Checks

- `cargo test -p brain_gateway` (`SQLX_OFFLINE` unset).

## Gotchas

- An out-of-credits payer is refused 403 with code `out_of_ai_credits` (message
  prefix, `x-macro-refusal` header, OpenAI `error.code`). Runtimes match the
  code, never the words; the host pauses the teammate
  (`services/agent_harness_service/src/teammates/credits.rs`).
- [contract/refusals.json](contract/refusals.json) pins refusal codes and bodies
  for every gateway and the teammate runtime's `refusal.test.ts`; change both
  ends together ([contract/README.md](contract/README.md)).
- OpenAI calls are forced to `store: false` and `service_tier: default`; stored
  state (`previous_response_id`, `conversation`, item references, `file_id`),
  `background` and hosted tools are refused, since they reach Macro's shared
  account or bill outside the meter.
- Gemini runs on Macro's paid keys only: a `key` query is refused, never
  forwarded. `cachedContent`, Google's own tools and `candidateCount > 1` are
  refused; other bodies pass unchanged, `thoughtSignature` parts included.
- Notices never follow a final `compaction_trigger` item; they wait for the
  next request.
- Caller headers never go upstream, and no `traceparent` goes to a vendor.
- Answers are read on a host tracker task, so a caller that hangs up gives its
  notices back at once while the rest drains (up to ten minutes) for usage;
  shutdown waits only 30 s for drains.
- Usage bills once, through the legacy `UsageRecorder` event; the tracking
  journal row only observes.

## Related

- [contract/README.md](contract/README.md) · `docs/design/agent-teammates.md`
- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
