# teammate_billing

## What it is

Part of agent teammates: their wakes (the runs of their brain, by the
server's clock) and their monthly spending limits. What a teammate costs is
not priced here: its model calls (and its computer's minutes) are priced at
API prices in `ai_usage` and charged by `ai_billing` like any seat's; the
limits read that same count (`ai_billing`'s `UsageReader`) and cap it.

## How it works

- The Anthropic gateway (`agent_harness_service/src/anthropic_gateway.rs`)
  stamps every `/brain/anthropic` message on its wake (`WakeStamp`): at the
  call's start and at its answer's end. The wake is
  `x-macro-agent-session-id` (UUIDv7, the vault's wake id). A call naming no
  wake goes on a synthetic wake per teammate per hour (`WakeId::unattributed`).
- The runtime calls `POST /brain/teammate/wakes/{id}/finish` when a wake is
  done (`agent_harness_service/src/teammates.rs`).
- Every brain route checks each call against the teammate's own limit and
  its team's on all its teammates (`TeammateSpending::gate`, reused a minute
  per teammate): 429 `teammate_budget_reached` at a limit, except a call of a
  wake that was running when the limit was reached, for up to
  `FINISH_WITHIN` (30 min). The runtime reads `POST /brain/teammate/budget`
  (`status`: heads-up at 80%, reached at 100%) to tell its owner in their DM.
  `/brain/anthropic` asks it directly; the OpenAI and Gemini routes
  (`crates/brain_gateway`) through `SpendingCap` (`teammates::BrainCap`),
  which stamps the call's wake first.

## Start here

- `src/domain/models.rs`: wake ids, and when a wake is running
  (`Wake::is_running`: not finished, a call within `WAKE_IDLE_CLOSE`, under
  `WAKE_MAX`).
- `src/domain/spending.rs`: month to date, the nearer limit as a share,
  the gate and its finish window, the team's month.
- `src/outbound/pg_wake_ledger.rs`, `src/outbound/pg_spending.rs`: the
  tables.

## Scope

- Owns: `teammate_wake`, `teammate_budget`, `teammate_team_budget`,
  `teammate_budget_reached`.
- Not here: the work log → `crates/teammate_work_log`; prices and charges →
  `crates/ai_usage`, `crates/ai_billing`; the routes and gateway hook →
  `services/agent_harness_service`.

## Checks

- `cargo test -p teammate_billing --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- A stamp on a finished wake, or on another teammate's wake id, is ignored.
- Spend is in US cents at provider cost (`SeatUsage::used_cents`), the
  month a calendar month in UTC. A team's month counts teammates removed
  since, by their wakes on the team.
- A changed limit, or a check under the limits, forgets the month's reach, so
  the next reach is news (and its finish window new).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
  · Skill: `cloud-storage-hexagonal-architecture`
