# teammate_work_log

What an agent teammate did, for the Activity tab of its DM: rows the teammate
writes (`note`) and rows code writes (take-over, hand-back, CAPTCHA, sign-in),
each linked to the task and entities it touched. A row's `detail` is its kind's
(`WorkLogEvent`, `src/domain/models.rs`); `CaptchaChallenge` and
`CaptchaOutcome` take exactly the runtime's values. Routes live in
`services/agent_harness_service/src/teammates/`; wakes in
`crates/teammate_billing`.

## Checks

- `cargo test -p teammate_work_log --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- The runtime may write `note`, `captcha`, `sign_in`, `self_change` (a change
  to its own layer) and `tests` (a landing's results); every link and the task
  must be visible to the teammate. A refusal names which
  (`NotVisible(RefusedLink)`: `task` or the link's type, never its id) in the
  403 and as `refused_type` on spans. `take_over`, `hand_back` and
  `revert_requested` come only from the harness (`write_system`).
- `captcha` and `sign_in` come from the guest and are informational: billing
  never reads the work log.
- A revert request comes only from a person on the teammate's team, never a
  teammate (`TeamMembership::is_teammate`), and names one of its own
  `self_change` rows; its id is derived from the teammate and the change, so
  asking twice stores one.
- Readers must share the teammate's team (`TeamMembership`, answered by the
  harness); links and the task they cannot view are left out, never the row.
- A stored row whose detail does not fit its kind fails the read; it is never
  hidden. A link whose entity type this build does not know (a CHECK admits
  only `EntityType`'s spellings) is left out with a `warn!`; a new
  `EntityType` variant needs a migration widening that CHECK.
- Ids are the writer's, so retries store one row; another teammate's id is a
  conflict. Never put summaries or details in telemetry.
