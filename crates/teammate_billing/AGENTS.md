# teammate_billing

## What it is

Part of agent teammates: billing a teammate's runtime on Macro's native time
tracking. The server measures when the teammate's brain worked and records it
as `runtime` time entries on the task it worked on, which nobody can change.

## How it works

- The Anthropic gateway (`agent_harness_service/src/anthropic_gateway.rs`)
  stamps every `/brain/anthropic` message on its wake (`WakeStamp`): at the
  call's start and at its answer's end, by the server's clock. The wake is
  `x-macro-agent-session-id` (UUIDv7, the vault's wake id), the task
  `x-macro-task` (a job; none is a reply), the owner's zone
  `x-macro-time-zone`. A call naming no wake goes on a synthetic wake per
  teammate per hour (`WakeId::unattributed`), so no runtime goes unrecorded.
- The runtime calls `POST /brain/teammate/wakes/{id}/finish` when a wake is
  done and `POST /brain/teammate/standing-task` for the task replies go on
  (`agent_harness_service/src/teammate_time.rs`).
- Every minute the worker (`TeammateBilling::run_pass`) settles ended wakes
  (`domain/settle.rs`) into `teammate_wake_segment` rows, then writes each
  segment as a time entry through `time_tracking`'s `RuntimeTimeLog`.

## Start here

- `src/domain/settle.rs`: the billing rule. A teammate works on one task at a
  time: billed time is the wall-clock union of its wakes; a job's span goes to
  its task; a reply overlapping a job adds nothing; a reply's other stretches
  go to the standing task; time a person drove its computer is nobody's.
- `src/domain/models.rs`: when a wake has ended (`Wake::ended_at`,
  `WAKE_IDLE_CLOSE`, `WAKE_MAX`), day cuts in the owner's zone, ids.
- `src/outbound/pg_wake_ledger.rs`: the tables and the settle transaction.
- `src/domain/pricing.rs`: what time costs. Agent time has one rate;
  computer time a rate per computer size (`ComputerPrices`), so a working
  hour is the agent's rate plus its computer's (`Prices::hourly`, served at
  `GET /teams/{team}/teammates/rates`). Prices are `teammate_price` rows
  (migrations seed the list price); a team's own price beats the list's, a
  size's own beats one for every size, then the latest in effect wins.

## Scope

- Owns: `teammate_wake`, `teammate_wake_segment`, `teammate_standing_task`,
  `teammate_price`, `teammate_budget`, `teammate_billing_day`.
- Not here: time entries → `crates/time_tracking`; take-overs →
  `crates/computer_screen`; the routes and gateway hook →
  `services/agent_harness_service`.

## Checks

- `cargo test -p teammate_billing --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- A reply settles only once no still-open job started before the reply
  ended, so jobs always win; every settle also takes away what is already
  claimed, and `teammate_wake_segment_no_overlap` (an exclusion constraint)
  refuses any overlap of one teammate's segments whatever the order.
- Settling holds `pg_advisory_xact_lock('teammate_wake:' || agent)`.
- A stamp on a settled wake, or on another teammate's wake id, is ignored.
- A segment whose job task is gone or out of reach moves to the standing task;
  standing segments wait (counted, `waiting_for_standing_task`) until the
  runtime registers one.
- Entry ids derive from the wake and the segment's start (`Segment::entry_id`),
  so retries record nothing twice.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
  · Skill: `cloud-storage-hexagonal-architecture`
