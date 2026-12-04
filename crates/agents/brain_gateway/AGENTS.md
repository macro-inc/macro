# brain_gateway

## What it is

Part of agent teammates: the harness routes a teammate's brain (Pi, in
`@macro-inc/teammate`) calls for providers other than Anthropic, on Macro
credits, billed as the agent's creator's AI usage (`BrainCaller::payer`)
and kept per agent: `/brain/openai/v1/responses` and
`/brain/google/v1beta/models/{model}:generateContent|streamGenerateContent`.
`/brain/anthropic` is still
`services/agent_harness_service/src/anthropic_gateway.rs`.

## How it works

`inbound/axum_router.rs` reads the bearer key, `x-macro-agent-loop`,
`x-macro-invocation` (a 400 when it is not a non-nil UUID) and the wake
(`x-macro-agent-session-id`, a 400 when it names no wake) → `domain/service.rs` authorizes the agent
(`BrainCallers`), stamps the call on its wake at its start and its answer's
end (`WakeStamps`, the host's teammate wake ledger), holds the body to
`core/src/request.rs`'s policy, puts the
agent's screen notices in a main-loop request (`core/src/notices.rs`,
`ScreenNotices`), forwards through `ProviderWire` (`outbound/src/openai.rs`,
`outbound/src/google.rs`), and
streams the answer back unchanged while `core/src/metering.rs` reads its usage
with `agent_loop::PassthroughUsage` and prices it with `agent_loop::price_call`.

## Scope

- Owns: the closed model list (`BrainModel`), what a request may ask a
  provider for, notice placement per wire format, metering a passed-through
  answer, the provider error shapes of refusals.
- Not here: agent keys, rollout, admission and holds → the host's
  `BrainCallers` (`agent_harness_service::brain_gateways`, over
  `anthropic_gateway::brain::BrainAccess`); notice storage and framing →
  `computer_screen` and `anthropic_gateway/screen_notices.rs`; usage
  parsing and pricing → `crates/ai/agent_loop` (`crates/ai/agent_loop/src/model/metering_http/passthrough.rs`,
  `crates/ai/agent_loop/src/model/metering/per_call.rs`).

## Recipes

- Add a model: `BrainModel` (variant, `provider`, `wire_id`) → its
  `ai_pricing` rows exist → `core/src/request/test.rs`'s allowlist message.
- Add a provider: `Provider` → `request::Target`/`Operation` and its policy →
  `notices::insert` → an outbound adapter → a router in `inbound` → the
  error shape in `axum_router::refusal`.

## Checks

- `cargo test -p brain_gateway_core -p brain_gateway_inbound -p brain_gateway_outbound`

## Gotchas

- A caller whose payer is out of AI credits
  (`CallerRefusal::OutOfAiCredits`) is refused 403 with the stable code
  `out_of_ai_credits` (`RefusalCode::OutOfAiCredits`): as the message's
  leading token (`out_of_ai_credits: <ai_billing's words>`), as the
  `x-macro-refusal` header (`REFUSAL_HEADER`), and as OpenAI's
  `error.code`. A runtime matches the code, never the words; the host
  pauses the teammate (`agent_harness_service/src/teammates/credits.rs`).
- `contract/refusals.json` pins the refusal codes, the header and every
  gateway's out-of-credits body; the gateways' tests (here and the
  harness's Anthropic and Fireworks gateways) and the teammate runtime's
  `refusal.test.ts` both test against it. Change a refusal on both ends.
- Every OpenAI call is forced to `store: false` and `service_tier: default`;
  `previous_response_id`, `conversation`, `prompt`, item references
  (`item_reference`, or an untyped item with no `role`), reasoning items
  without `encrypted_content`, any `file_id`, `background` and hosted tools
  (in `tools` or in an input item's `tools`) are refused: they reach state
  on Macro's shared OpenAI account or bill outside the token meter.
- Notices never follow a final `compaction_trigger` item; they wait for the
  next request.
- Gemini runs on Macro's paid keys only: a `key` query is refused, never
  forwarded, and the only query is `alt=sse` on a stream. Gemini 4 Neon is
  served only when the host passes the Gemini 4 key (`ENABLE_GEMINI_4_MODELS`
  with `GOOGLE_GEMINI_FRONTIER_API_KEY`). `cachedContent`, Google's own tools
  and `candidateCount > 1` are refused; the body otherwise goes unchanged, so
  `thoughtSignature` parts reach Gemini as sent.
- The caller's headers never go upstream, and no `traceparent` goes to a
  vendor.
- The provider's answer is read on a task of the host's tracker, so a
  caller that hangs up (or leaves a chunk unread for five minutes) gives its
  notices back at once while the rest is drained (up to ten minutes) for
  its usage. Shutdown waits only 30 s for those drains.
- Usage bills once, through the legacy `UsageRecorder` event; the tracking
  journal row (run = `x-macro-invocation`, or a fresh run without one) only observes,
  and records why when usage is missing.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
- Spec: "Spec: Brain on Pi" (agent teammates train, step 32)
