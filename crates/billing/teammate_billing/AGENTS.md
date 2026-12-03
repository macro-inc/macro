# teammate_billing

## What it is

Part of agent teammates: their wakes, the runs of their brain, by the server's
clock, and their pauses while the payer (the agent's creator) is out of AI
credits. What a teammate costs is not measured here: its model calls are
priced at API prices in `ai_usage` and charged by `ai_billing` to its creator.

## How it works

- Every brain gateway stamps each model call on its wake (`WakeStamp`): at
  the call's start and at its answer's end. The Anthropic gateway
  (`agent_harness_service/src/anthropic_gateway.rs`) stamps
  `/brain/anthropic` messages; the OpenAI and Gemini gateway
  (`crates/agents/brain_gateway`, through its `WakeStamps` port) stamps every call.
  A wake none of whose calls were stamped finishes `unknown`. The wake is
  `x-macro-agent-session-id` (`WAKE_HEADER`, UUIDv7, the vault's wake id),
  read by `WakeId::from_header` (`crates/types/agent_wake`, shared with the vault)
  on every route: a call that sends none is on
  no wake and is not stamped; one that sends a header naming no wake
  (not a recent UUIDv7) is refused with a 400.
- The runtime calls `POST /brain/teammate/wakes/{id}/finish` when a wake is
  done (`agent_harness_service/src/teammates.rs`).
- Credit pauses (`core/src/credits.rs`): a brain route whose admission
  refuses a teammate's payer for credits answers 403 coded
  `out_of_ai_credits` and opens the teammate's pause (`CreditPauses::paused`;
  one open per teammate, by a partial unique index), keeping the payer's
  plan and billing period then. A replica that runs the computer operator
  sweeps every `SWEEP_EVERY` (60 s): it asks who pays for each paused
  teammate now (`Payers`: the creator, else the team's owner), reads each
  payer's standing once (`PayerStandings`, `ai_billing`'s `AiStandingReader`,
  read as admission reads it), a few at once, and closes the pauses of
  payers who can spend again (a conditional close: of replicas racing, one
  wins) with a reason and the remaining headroom. A new billing period on
  the same plan is `allowance_reset` (`month_rolled_over` on the free plan);
  anything else, a plan change included, is `credits_added`. Then it claims
  closed pauses still owed a wake (`FOR UPDATE SKIP LOCKED`, an attempt
  counted at the claim) and wakes the computer (`WakeCause::UsageRestored`),
  retrying a failed wake after 2^n minutes, `MAX_WAKE_ATTEMPTS` times. The
  runtime reads closed pauses as `usage.restored` events from `POST
  /brain/teammate/usage-restored` `{"after": <id>|null}`, by the UUIDv7
  minted at the close. There is no hook on a credit purchase: the sweep
  notices it within a minute.

## Start here

- `core/src/models.rs`: wake ids, and when a wake is running
  (`Wake::is_running`: not finished, a call within `WAKE_IDLE_CLOSE`, under
  `WAKE_MAX`).
- `core/src/credits.rs`: credit pauses, the sweep and its reasons.
- `outbound/src/pg_wake_ledger.rs`, `outbound/src/pg_credit_pauses.rs`: the
  tables.

## Scope

- Owns: `teammate_wake`, `teammate_credit_pause`.
- Not here: the work log → `crates/agents/teammate_work_log`; prices and charges →
  `crates/billing/ai_usage`, `crates/billing/ai_billing`; the routes and gateway hook →
  `services/agent_harness_service`.

## Checks

- `cargo test -p teammate_billing_core -p teammate_billing_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- A stamp on a finished wake, or on another teammate's wake id, is ignored.
- `remaining` is `remaining_cents` (US cents at provider cost) when the
  pause closed; none when nothing bounds it (enterprise, or enforcement off).
- Event ids are minted on the replica that closes the pause, so the
  runtime's cursor assumes replicas' clocks agree far within a minute.
- A teammate on no team (no seat) is left paused: nobody pays for it.
- Metrics: `teammate.usage.paused` {denial, outcome},
  `teammate.usage.restored` {reason}, `teammate.usage.sweep_failures`,
  `teammate.usage.restore_wakes` {outcome: woken, failed, gave_up,
  unrecorded}.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
  · Skill: `cloud-storage-hexagonal-architecture`
