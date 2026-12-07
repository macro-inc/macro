# ai_usage

Logs AI usage with cost from model id and token counts (or audio duration, or
vendor-billed credits), feeding `ai_billing`'s admission and ledger. Plan
allowances, credits and settlement live in `ai_billing`, which reads this
crate's financial usage and never recomputes cost. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Recipes

- Price a new model: `core/src/financial.rs` (rate entry) → `src/config.rs`
  (if a new Doppler-sourced rate) → test in `src/config/test.rs`.
- Mark a feature non-billable: `NON_BILLABLE_AI_FEATURES` in
  `core/src/counting.rs`.

## Checks

- `cargo test -p ai_usage_core -p ai_usage_inbound -p ai_usage_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- `UsageRecorder` (analytics) is best-effort and never fails the originating
  call; `FinancialUsage` (billable) is awaited and fail-closed. Don't conflate
  them when adding a recording path.
- Read prices from the `ai_effective_pricing` view, never `ai_pricing`: it
  applies `ai_pricing_discount`, a per-model input and output percent off
  (input's also covers cache, audio and provider-credit rates). Gemini 4
  Hydrogen, like Gemini 3.8 Flash before it, is discounted to DeepSeek V4.1
  Flash's $0.30 / $1.20.
- `UsageContext::with_agent_api_key` marks usage an agent's own API key paid
  for: stored with `agent_api_key_id` and never counted. Set it only on calls
  that actually authenticate with that key.
- `UsageContext::with_agent_session` stores the call's `agent_session_id`. A
  session's tools get a recorder wrapped in `for_agent_session`, which stamps
  events that name none. A service that keeps the recorder it was built with
  (image generation) gets no stamp and must carry the session in its request.
- `UsageContext::with_agent_user` keeps the agent teammate in `agent_user_id`
  while its creator (`user_id`) pays from their allowance, credits and overage.
  The tracking journal (`TrackedInvocation.user`) stays the agent: it
  attributes, never funds. `count_usage` says only whether a call counts
  against an allowance (enforcement on, billable feature, not the system user,
  no bot's own key), never what it cost.
- `message_translation` is non-billable but recorded per model attempt, including part retries.
- `UsageContext::with_routine` records the routine, run and step a call was
  made for. Code's calls are stamped by `for_requests` from the credential, so
  a handler that records in a spawned task spawns it in
  `agent_correlation::context::capture`.
- `PgUsageRepo::insert_usage` announces counted rows on the `ai_usage_changed`
  NOTIFY channel (`outbound/usage_changes.rs`) for live usage meters, off the
  insert path and at most once a second per seat (trailing); a failed
  announcement never fails or retries the write.
