# teammate_billing

## What it is

Part of agent teammates: their wakes, the runs of their brain, by the server's
clock. What a teammate costs is not measured here: its model calls are priced
at API prices in `ai_usage` and charged by `ai_billing` like any seat's. A
spending limit (next) lets a wake that was running when the limit was reached
finish.

## How it works

- The Anthropic gateway (`agent_harness_service/src/anthropic_gateway.rs`)
  stamps every `/brain/anthropic` message on its wake (`WakeStamp`): at the
  call's start and at its answer's end. The wake is
  `x-macro-agent-session-id` (`WAKE_HEADER`, UUIDv7, the vault's wake id),
  read by `WakeId::from_header` (`crates/types/agent_wake`, shared with the vault)
  on every route: a call that sends none is on
  no wake and is not stamped; one that sends a header naming no wake
  (not a recent UUIDv7) is refused with a 400.
- The runtime calls `POST /brain/teammate/wakes/{id}/finish` when a wake is
  done (`agent_harness_service/src/teammates.rs`).

## Start here

- `src/domain/models.rs`: wake ids, and when a wake is running
  (`Wake::is_running`: not finished, a call within `WAKE_IDLE_CLOSE`, under
  `WAKE_MAX`).
- `src/outbound/pg_wake_ledger.rs`: the table.

## Scope

- Owns: `teammate_wake`.
- Not here: the work log → `crates/agents/teammate_work_log`; prices and charges →
  `crates/billing/ai_usage`, `crates/billing/ai_billing`; the routes and gateway hook →
  `services/agent_harness_service`.

## Checks

- `cargo test -p teammate_billing --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- A stamp on a finished wake, or on another teammate's wake id, is ignored.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
  · Skill: `cloud-storage-hexagonal-architecture`
