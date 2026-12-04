# ai_usage

## What it is

Part of billing: a robust log of AI usage with cost computed from model id
and token counts (or audio duration, or provider credits a vendor such as
Tavily bills), feeding `ai_billing`'s admission and ledger decisions, plus a
flexible admin query API.

## Start here

- `src/lib.rs` doc comment: the layering (`domain`/`outbound`/`inbound`)
  and the split between best-effort analytics tracking and the awaited,
  fail-closed `FinancialUsage` capability for billable traffic.
- `src/domain/financial.rs` + `src/domain/financial_service.rs`: immutable
  provider cost evidence and exact customer-money calculation.
- `src/domain/tracking.rs`: `UsageTracking` — the always-recorded log, used
  for analytics regardless of billing status.
- `src/domain/counting.rs`: `is_billable_feature` and the
  `NON_BILLABLE_AI_FEATURES` allowlist.
- `src/outbound/pg_usage_repo.rs`, `pg_tracking_repo.rs`,
  `pg_financial_usage_repo.rs`: the Postgres adapters.

## Scope

- Owns: pricing a model invocation and logging usage/cost.
- Not here: plan allowances, credits, and settlement → `ai_billing` (reads
  this crate's financial usage, never recomputes cost itself).

## Boundaries

- Depends on: none notable outside the workspace-hack set.
- Used by: `agent`, `agent_session`, `agent_harness`, `agent_trigger`,
  `ai_billing`, `ai_tools`, `anthropic`, `call`,
  `documents`, `import`, `image_generation`, `memory`, `channel_bots`,
  `agent_inmem`, `dictation`, `task_dedup`, `jev`.

## Recipes

- Price a new model: `src/domain/financial.rs` (rate entry) →
  `src/config.rs` (if a new Doppler-sourced rate) → test in
  `src/config/test.rs`.
- Mark a feature non-billable: `src/domain/counting.rs`'s
  `NON_BILLABLE_AI_FEATURES`.

## Checks

- `cargo test -p ai_usage` (`SQLX_OFFLINE` unset).

## Gotchas

- `UsageRecorder` (analytics) is best-effort and never fails the
  originating call; `FinancialUsage` (billable) is awaited and fail-closed
  — don't conflate the two when adding a new recording path.
- Read prices from the `ai_effective_pricing` view, never `ai_pricing`
  directly: it applies `ai_pricing_discount`, a per-model input and output
  percent off (input's also covers cache, audio and provider-credit rates). Gemini 4 Hydrogen,
  like Gemini 3.8 Flash before it, is discounted to DeepSeek V4.1 Flash's $0.30 / $1.20.
- `UsageContext::with_agent_api_key` marks usage an agent's own API key paid
  for: it is stored with `agent_api_key_id` and never counted. Set it only
  on calls that actually authenticate with that key.
- `UsageContext::with_agent_session` stores the agent session a call is part
  of in `agent_session_id`. A session's tools get a recorder wrapped in
  `for_agent_session`, which stamps the session on any event that names
  none. A service that keeps the recorder it was built with (image
  generation) gets no stamp and must carry the session in its request.
- `UsageContext::with_agent_user` keeps the agent teammate that made a call
  billed to its creator (`user_id`) in `agent_user_id`, so each call says
  which agent made it while its creator's allowance, credits and overage
  pay for it. The tracking
  journal (`TrackedInvocation.user`) stays the agent that made the call: it
  attributes, it never funds. `count_usage` says only whether a call counts
  against an allowance (enforcement on, a billable feature, not the system
  user, no bot's own key), never what it cost.
- `UsageContext::with_routine` stores the routine a call was made for
  (`routine_id`, `routine_root_id`: the parent of a sub-routine) and the run
  and step (`routine_run_id`, `routine_step`). A condition check shares its
  run's id; a code rewrite outside any run has none. Code's calls are
  stamped by `for_requests`, which reads the agent session and routine run
  the request's credential proves when the event is recorded, so a handler
  that records in a spawned task must spawn it in
  `agent_correlation::context::capture`.

## Related

- Rules: `.agents/rules/config-and-service-urls.md`
