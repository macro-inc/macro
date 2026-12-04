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

- `core/src/models.rs`: `WorkLogEvent`, each kind with its detail.
- `core/src/service.rs`: who may write which kind, and what a reader sees.
- `core/src/ports.rs`: storage, entity visibility, and `TeamMembership`
  (teams, from their owners; the harness answers it).
- `outbound/src/pg_work_log.rs`: the tables and the read.

## Scope

- Owns: `teammate_work_log`, `teammate_work_log_entity`.
- Not here: the routes → `services/agent_harness_service/src/teammates/`
  (`POST /brain/teammate/work-log` and `GET
  /brain/teammate/work-log/revert-requests` with the teammate's key, `GET
  /teammates/{agent}/work-log` and `POST
  /teammates/{agent}/work-log/{log_id}/revert` for people); wakes →
  `crates/billing/teammate_billing`.

## Checks

- `cargo test -p teammate_work_log_core -p teammate_work_log_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- The runtime may write `note`, `captcha`, `sign_in`, `self_change` (a change
  to its own layer) and `tests` (a landing's results); every link and the
  task (a Macro task: a document) must be visible to the teammate; a refusal
  names which (`NotVisible(RefusedLink)`: `task` or the link's type, never
  its id) in the 403 and as `refused_type` on the spans. `take_over`,
  `hand_back` and `revert_requested` come only from the harness
  (`write_system`).
- `captcha` and `sign_in` come from the guest and are informational: billing
  never reads the work log.
- A revert request comes only from a person on the teammate's team, never a
  teammate (`TeamMembership::is_teammate`), and names one of its own
  `self_change` rows; its id is derived from the teammate and the change, so
  asking twice stores one. The teammate pages through its requests (an index
  holds only them) and keeps which it acted on in its own changes log.
- Readers must share the teammate's team (`TeamMembership`, which the
  harness answers from `crates/agents/team_agents` and entity access); links and the
  task they cannot view are left out, never the row.
- A stored row whose detail does not fit its kind, or whose link has an
  unknown entity type, fails the read; it is never hidden.
- Ids are the writer's, so retries store one row; another teammate's id is a
  conflict.
- Never put summaries or details in telemetry.
