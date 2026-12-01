# teammate_work_log

## What it is

Part of agent teammates: what a teammate did, for the Activity tab of its DM.
Rows the teammate writes (`note`) and rows code writes (take-over, hand-back,
CAPTCHA, sign-in), each linked to the task and entities it touched.

## Start here

- `src/domain/service.rs`: who may write which kind, and what a reader sees.
- `src/outbound/pg_work_log.rs`: the tables, and the read that adds each
  row's billed runtime minutes (runtime `time_entry` rows of its wake).

## Scope

- Owns: `teammate_work_log`, `teammate_work_log_entity`.
- Not here: the routes → `services/agent_harness_service/src/teammate_time.rs`
  (`POST /brain/teammate/work-log` with the teammate's key,
  `GET /teammates/{agent}/work-log` for people); billed time →
  `crates/teammate_billing`.

## Checks

- `cargo test -p teammate_work_log --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- The runtime may write `note`, `captcha` and `sign_in`; every link and the
  task must be visible to the teammate. `take_over` and `hand_back` come only
  from the harness (`write_system`). `captcha` and `sign_in` come from the
  guest and are informational: billing never reads the work log.
- Readers must share the teammate's team (`team_agents` + `team_user`); links
  and the task they cannot view are left out, never the row.
- Ids are the writer's, so retries store one row; another teammate's id is a
  conflict.
- Never put summaries or details in telemetry.
