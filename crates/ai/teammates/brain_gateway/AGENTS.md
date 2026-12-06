# brain_gateway

Role model for `pattern-metered-gateway`; keep it exemplary, change the skill when you change the shape.

Agent teammates' model gateway for providers other than Anthropic, on Macro credits billed
as the agent creator's AI usage (`BrainCaller::payer`): `/brain/openai/v1/responses` and
`/brain/google/v1beta/models/{model}:generateContent|streamGenerateContent`.
`/brain/anthropic` is `services/agent_harness_service/src/anthropic_gateway.rs`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Scope

- Owns: the closed model list (`BrainModel`), request policy, notice placement per wire
  format, metering a passed-through answer, refusal shapes.
- Not here: agent keys, rollout and admission →
  `services/agent_harness_service/src/brain_gateways.rs`; notice storage →
  `computer_screen`; usage parsing and pricing → `crates/ai/primitives/agent_loop/src/model/metering*`.

## Recipes

- Add a model: `BrainModel` (variant, `provider`, `wire_id`) → its `ai_pricing` rows →
  the allowlist message in `core/src/request/test.rs`.
- Add a provider: `Provider` → `request::Target`/`Operation` and policy →
  `notices::insert` → outbound adapter → router in `inbound/src/` → error shape in
  `axum_router::refusal`.

## Checks

- `cargo test -p brain_gateway_core -p brain_gateway_inbound -p brain_gateway_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- An out-of-credits payer is refused 403 with code `out_of_ai_credits` (message prefix,
  `x-macro-refusal` header, OpenAI `error.code`). Runtimes match the code, never the
  words; the host pauses the teammate (`agent_harness_service`'s `teammates/credits.rs`).
- [contract/refusals.json](contract/refusals.json) pins refusal codes and bodies for every
  gateway and the teammate runtime's `refusal.test.ts`; change both ends together
  ([contract/README.md](contract/README.md)).
- OpenAI calls are forced to `store: false` and `service_tier: default`; stored state
  (`previous_response_id`, `conversation`, item references, `file_id`), `background` and
  hosted tools are refused: they reach Macro's shared account or bill outside the meter.
- Gemini runs on Macro's paid keys only: a `key` query is refused, never forwarded.
  `cachedContent`, Google's own tools and `candidateCount > 1` are refused; other bodies
  pass unchanged, `thoughtSignature` parts included.
- Notices never follow a final `compaction_trigger` item; they wait for the next request.
- Caller headers never go upstream, and no `traceparent` goes to a vendor.
- Answers are read on a host tracker task: a caller that hangs up gives its notices back
  at once while the rest drains (up to ten minutes) for usage; shutdown waits only 30 s.
- Usage bills once, through the legacy `UsageRecorder` event; the tracking journal row
  only observes. Malformed `x-macro-invocation` (non-UUID / nil) returns 400.
