# teammate_billing

Agent teammates' wakes (runs of their brain, by the server's clock) and their pauses while
the payer (the creator) is out of AI credits. Cost is not measured here: model calls are
priced at API prices in `ai_usage` and charged to the creator by `ai_billing`. Owns
`teammate_wake` and `teammate_credit_pause`; the work log is `crates/ai/teammates/teammate_work_log`;
the routes and gateway hook are in `services/agent_harness_service`. Layers: `core`, `outbound`.

## Wakes

- Brain gateways stamp each model call on its wake (`WakeStamp`) at the call's start and
  its answer's end: `agent_harness_service/src/anthropic_gateway.rs` for
  `/brain/anthropic`, `crates/ai/teammates/brain_gateway` (`WakeStamps` port) for every OpenAI and Gemini
  call. A wake none of whose calls were stamped finishes `unknown`.
- The wake is `x-macro-agent-session-id` (`WAKE_HEADER`, UUIDv7, the vault's wake id), read
  by `WakeId::from_header` (`crates/types/agent_wake`) on every route. A call without it is on no
  wake; a header naming no wake (not a recent UUIDv7) gets a 400.
- The runtime calls `POST /brain/teammate/wakes/{id}/finish`. `Wake::is_running`: not
  finished, a call within `WAKE_IDLE_CLOSE`, under `WAKE_MAX`.

## Credit pauses (`core/src/credits.rs`)

- A brain route whose admission refuses the payer for credits answers 403
  `out_of_ai_credits` and opens the teammate's pause (one open per teammate, by a partial
  unique index), keeping the payer's plan and billing period.
- A replica running the computer operator sweeps every `SWEEP_EVERY` (60 s): it finds each
  paused teammate's payer now (`Payers`: creator, else the team's owner), reads each
  payer's standing once as admission does (`PayerStandings`), and closes pauses of payers
  who can spend again (a conditional close: one racing replica wins). Same plan, new
  period: `allowance_reset` (`month_rolled_over` on free); anything else: `credits_added`.
- It then claims closed pauses owed a wake (`FOR UPDATE SKIP LOCKED`, attempt counted at
  the claim) and wakes the computer (`WakeCause::UsageRestored`), retrying after 2^n
  minutes up to `MAX_WAKE_ATTEMPTS`. The runtime reads them as `usage.restored` from `POST
  /brain/teammate/usage-restored` `{"after": <id>|null}`. No purchase hook: the sweep
  notices within a minute.

## Checks

- `cargo test -p teammate_billing_core -p teammate_billing_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- A stamp on a finished wake, or on another teammate's wake id, is ignored.
- `remaining` is `remaining_cents` (US cents at provider cost) at the close; none when
  nothing bounds it (enterprise, or enforcement off).
- Event ids are UUIDv7s minted on the closing replica: the runtime's cursor assumes replica
  clocks agree far within a minute.
- A teammate on no team (no seat) stays paused: nobody pays for it.
- Metrics: `teammate.usage.paused`, `teammate.usage.restored`,
  `teammate.usage.sweep_failures`, `teammate.usage.restore_wakes`.
