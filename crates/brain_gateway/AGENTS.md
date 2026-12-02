# brain_gateway

## What it is

Part of agent teammates: the harness routes a teammate's brain (Pi, in
`@macro-inc/teammate`) calls for providers other than Anthropic, on Macro
credits: `/brain/openai/v1/responses` and
`/brain/google/v1beta/models/{model}:generateContent|streamGenerateContent`.
`/brain/anthropic` is still
`services/agent_harness_service/src/anthropic_gateway.rs`.

## How it works

`inbound/axum_router.rs` reads the bearer key, `x-macro-agent-loop` and
`x-macro-invocation` → `domain/service.rs` authorizes the agent
(`BrainCallers`), holds the body to `domain/request.rs`'s policy, puts the
agent's screen notices in a main-loop request (`domain/notices.rs`,
`ScreenNotices`), forwards through `ProviderWire` (`outbound/openai.rs`,
`outbound/google.rs`), and
streams the answer back unchanged while `domain/metering.rs` reads its usage
with `agent::PassthroughUsage` and prices it with `agent::price_call`.

Before forwarding, every call is checked against the teammates' monthly
spending cap (`crates/teammate_billing`'s `SpendingCap`, a required
`BrainGateway::new` argument; the harness passes the same `TeammateCap`
every brain route asks): 429 at a limit (`rate_limit_error` /
`RESOURCE_EXHAUSTED`), except a call of a wake that was running when the
limit was reached. The wake is `x-macro-agent-session-id`, read by
`WakeId::from_header`: no header is no wake, and a header that names no wake
(not a recent UUIDv7) is a 400. `x-macro-invocation` is only the journal's
run, never a wake.

## Scope

- Owns: the closed model list (`BrainModel`), what a request may ask a
  provider for, notice placement per wire format, metering a passed-through
  answer, the provider error shapes of refusals.
- Not here: agent keys, rollout, admission and holds → the host's
  `BrainCallers` (`agent_harness_service::brain_gateways`, over
  `anthropic_gateway::brain::BrainAccess`); notice storage and framing →
  `computer_screen` and `anthropic_gateway/screen_notices.rs`; usage
  parsing and pricing → `crates/agent` (`metering_http/passthrough.rs`,
  `metering/per_call.rs`).

## Recipes

- Add a model: `BrainModel` (variant, `provider`, `wire_id`) → its
  `ai_pricing` rows exist → `request/test.rs`'s allowlist message.
- Add a provider: `Provider` → `request::Target`/`Operation` and its policy →
  `notices::insert` → an outbound adapter → a router in `inbound` → the
  error shape in `axum_router::refusal`.

## Checks

- `cargo test -p brain_gateway`

## Gotchas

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
  journal row (run = `x-macro-invocation` when it is a UUID) only observes,
  and records why when usage is missing.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
- Spec: "Spec: Brain on Pi" (agent teammates train, step 32)
