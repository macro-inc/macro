# teammate_broadcast

## What it is

Emergency broadcasts to agent teammates: each file added to
`teammates/broadcasts/` on main is sent by CI as a notice (text every matching
teammate must read now), a stop (no work, no model calls, no wake) or a
resume, once per file id, and the audit shows who got it.

## How it works

`send` (under an advisory lock, so `seq` order is commit order) returns the
earlier broadcast for a resent id with the same content hash, refuses one with
different content, and otherwise stores a `teammate_broadcast` row and one
`teammate_broadcast_delivery` per teammate it matches now (team, release
channel, runtime version), then `NOTIFY teammate_broadcast_sent`. Each teammate long-polls its deliveries
(`pending`, ordered by `seq`) and acks them. A stop is a standing rule: the
newest stop or resume that matches a teammate *now* decides
(`teammate_broadcast_standing` view), so a teammate created or woken during a
stop is stopped too, and `pending` hands it the stop it never got.

## Start here

- `src/domain/models.rs`: kinds, targets, the message id and its source.
- `src/outbound/pg.rs` and the migration `*_teammate_broadcast.sql`: the fan-out
  and the two views.

## Scope

- Owns: broadcasts, deliveries, idempotent sends, the standing-stop rule.
- Not here: the routes, the stopped-brain refusal and the long-poll wake-up →
  `services/agent_harness_service/src/teammate_broadcasts.rs`; keeping a
  stopped computer asleep → `hosted_runtimes` `admit_wake`; the teammate's
  handling → `packages/teammate/behavior/capabilities/broadcast/`.

## Checks

- `cargo test -p teammate_broadcast` (`SQLX_OFFLINE` unset, a migrated MacroDB).

## Gotchas

- `hosted_runtimes` reads `teammate_broadcast_standing` in `admit_wake`; change
  the view's columns and that query together.
- Receipts and spans carry `agent_credentials::telemetry_id`, never the
  email-bearing user id or the broadcast text.
