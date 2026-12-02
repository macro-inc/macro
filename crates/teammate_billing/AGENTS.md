# teammate_billing

## What it is

Part of agent teammates: their wakes (the runs of their brain, by the
server's clock) and their monthly spending limits. What a teammate costs is
not priced here: its model calls are priced at API prices in `ai_usage` and
charged by `ai_billing` like any seat's; the limits read that same count
(`ai_billing`'s `UsageReader`) and cap it.

## How it works

- Every brain route stamps each of a teammate's model calls on its wake
  (`WakeStamp`): at the call's start, through the cap (below), and on
  `/brain/anthropic` again at its answer's end. The wake is
  `x-macro-agent-session-id` (`WAKE_HEADER`, UUIDv7, the vault's wake id),
  read by `WakeId::from_header` (`crates/agent_wake`, shared with the vault)
  on every route: a call that sends none is on
  no wake and is not stamped; one that sends a header naming no wake
  (not a recent UUIDv7) is refused with a 400.
- The runtime (#12660) calls `POST /brain/teammate/wakes/{id}/finish` when
  a wake is done (`agent_harness_service/src/teammates.rs`).
- One cap on every brain route (`SpendingCap`, implemented by
  `cap::TeammateCap`): `/brain/anthropic`, `/brain/fireworks`,
  `/brain/inference/{stt,tts}`, `/brain/captcha/{runs,solve,recognize}`, and
  the OpenAI and Gemini routes of `crates/brain_gateway`, each holding an
  `Arc<dyn SpendingCap>` the harness composes once. It stamps the call's
  wake, then checks the teammate's own limit and its team's on all its
  teammates (`TeammateSpending::gate`, reused a minute per teammate):
  `CapRefusal::Reached` (429 `teammate_budget_reached`) at a limit, except a
  call of a wake that was running when the limit was reached, for up to
  `FINISH_WITHIN` (30 min); `CapRefusal::Unavailable` (503) when the limits
  can't be read, never a pass. The month's first refusal is told on
  `ReachedLog` (the teammate's work log). The runtime (#12660,
  #12866) reads `POST /brain/teammate/budget` (`status`: heads-up at 80%, reached at 100%) to
  tell its owner in their DM.
- Teams and roles come through the `Teams` port, which the harness answers
  from their owners (`crates/team_agents`, entity access); this crate reads
  only its own tables.

## Start here

- `src/domain/models.rs`: wake ids, and when a wake is running
  (`Wake::is_running`: not finished, a call within `WAKE_IDLE_CLOSE`, under
  `WAKE_MAX`).
- `src/domain/spending.rs`: month to date, the nearer limit as a share,
  the gate and its finish window, the team's month.
- `src/domain/cap.rs`: the cap every brain route asks.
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
- Spend is in US cents at provider cost (`SeatUsage::used_cents`;
  `Currency::Usd`, the only currency), the month a calendar month in UTC. A team's month counts teammates removed
  since, by their wakes on the team.
- A changed limit, or a check under the limits, forgets the month's reach, so
  the next reach is news (and its finish window new).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
  · Skill: `cloud-storage-hexagonal-architecture`
