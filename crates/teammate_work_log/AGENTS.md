# teammate_work_log

## What it is

Part of agent teammates: what a teammate did, for the Activity tab of its DM.
Rows the teammate writes (`note`) and rows code writes (take-over, hand-back,
CAPTCHA, sign-in), each linked to the task and entities it touched. A row's
`detail` is its kind's (`WorkLogEvent`): a note's own facts, a take-over's
driver, a hand-back's driver and reason, a CAPTCHA's challenge and outcome
(`CaptchaChallenge`, `CaptchaOutcome`: exactly the runtime's values; any
other is refused), a sign-in's vault item.

## Start here

- `src/domain/models.rs`: `WorkLogEvent`, each kind with its detail.
- `src/domain/service.rs`: who may write which kind, and what a reader sees.
- `src/domain/ports.rs`: storage, entity visibility, and `TeamMembership`
  (teams, from their owners; the harness answers it).
- `src/outbound/pg_work_log.rs`: the tables and the read.

## Scope

- Owns: `teammate_work_log`, `teammate_work_log_entity`.
- Not here: the routes → `services/agent_harness_service/src/teammates/`
  (`POST /brain/teammate/work-log` with the teammate's key,
  `GET /teammates/{agent}/work-log` for people); wakes →
  `crates/teammate_billing`.

## Checks

- `cargo test -p teammate_work_log --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- The runtime (#12660) may write `note`, `captcha` and `sign_in`; every link and the
  task must be visible to the teammate. `take_over` and `hand_back` come only
  from the harness (`write_system`), and `budget_reached` from the spending
  cap (`crates/teammate_billing`) when a teammate first reaches a monthly
  limit. `captcha` and `sign_in` come from the
  guest and are informational: billing never reads the work log.
- Readers must share the teammate's team (`TeamMembership`, which the
  harness answers from `crates/team_agents` and entity access); links and the
  task they cannot view are left out, never the row.
- A stored row whose detail does not fit its kind, or whose link has an
  unknown entity type, fails the read; it is never hidden.
- Ids are the writer's, so retries store one row; another teammate's id is a
  conflict.
- Never put summaries or details in telemetry.
