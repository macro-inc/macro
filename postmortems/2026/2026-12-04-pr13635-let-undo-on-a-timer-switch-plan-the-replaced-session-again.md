---
pr: 13635
title: "fix(time-tracking): let Undo on a timer switch plan the replaced session again"
date: 2026-12-04
area: "time-tracking"
crates:
  - "time_tracking"
  - "graphql_time_tracking"
  - "web"
  - "sdk"
  - "docs"
paths:
  - ".sqlx/query-81e45bcecfbed71fdb8b4682c9bc0964659ea9c4855457dcb137bb8f67092daa.json"
  - ".sqlx/query-ea89c2b8e99af754badf0e187826c7f33ffba7bc562f38844dd90f2aecfac0d9.json"
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/time-tracking/primitives/create-planned-sessions.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer.test.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer.ts"
  - "apps/web/src/features/time-tracking/queries/planned-sessions.ts"
  - "apps/web/src/features/time-tracking/queries/timer.test.ts"
  - "apps/web/src/features/time-tracking/queries/timer.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/replacedSession.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/startTimerRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/startTimerRequestRestoreSession.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/startedTimer.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/startedTimerStoppedReplacedSession.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/startedTimerStoppedReplacedSessionId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/time-tracking.graphql"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/graphql_time_tracking/AGENTS.md"
  - "crates/graphql_time_tracking/src/inputs.rs"
  - "crates/graphql_time_tracking/src/inputs/test.rs"
  - "crates/graphql_time_tracking/src/mutation.rs"
  - "crates/graphql_time_tracking/src/objects.rs"
  - "crates/time_tracking/AGENTS.md"
  - "crates/time_tracking/src/domain/models.rs"
  - "crates/time_tracking/src/domain/planned.rs"
  - "crates/time_tracking/src/domain/ports.rs"
  - "crates/time_tracking/src/domain/service.rs"
  - "crates/time_tracking/src/domain/service/planned/test.rs"
  - "crates/time_tracking/src/inbound/axum_router.rs"
  - "crates/time_tracking/src/outbound/pg_time_repo.rs"
  - "crates/time_tracking/src/outbound/pg_time_repo/planned/test.rs"
  - "crates/time_tracking/src/outbound/pg_time_repo/test.rs"
  - "crates/time_tracking/src/test_support.rs"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/tasks.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "postmortems/2026/2026-12-04-pr13635-let-undo-on-a-timer-switch-plan-the-replaced-session-again.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: written
---

# fix(time-tracking): let Undo on a timer switch plan the replaced session again

[#13635](https://github.com/macro-inc/macro/pull/13635), merged 2026-12-04.

## Symptom

With a timer running from a planned block, starting a timer on another task
logs the first one, and the logged entry replaces the block. Undo on that
switch restarted the first timer and deleted the entry, but the planned block
did not come back, and the restarted timer was no longer linked to a session,
so stopping it again replaced nothing.

## Root cause

The switch deleted the planned session in the start's transaction and its
reply named only the session's id (`stoppedReplacedSessionId`). Undo had no
span to plan it again with, and `startTimer` had no way to recreate a session:
a start could only link one that still existed, so `undoSwitch` restarted the
timer with `startedAt` alone.

## Fix

The start's reply now carries the replaced session as it stood
(`stoppedReplacedSession`: its id and span), and `startTimer` takes it back as
`restoreSession`: the session is planned again under its id over the same span
in the start's transaction, with the planning checks, and the new timer is
linked to it. `undoSwitch` sends it, and when a server refuses it (one without
the field, or a session it cannot plan again) it restarts the timer on its own
as before. If deleting the entry then fails, Undo discards the restarted timer
and removes the restored session, so the entry stays the one record of the
interval. The restart's reply puts the restored block back on the cached
planned windows and its task's list at once, as a switch's reply takes it off
them, instead of waiting for the `plannedSessions` push; a session the cache
holds at another span is left to the push.

## How it was found

Code reading while adding timers started from planned sessions.

## Prevention

Repository and service tests plan a session, start from it, switch, and undo
with the returned session: the session is back under its id with its span,
the restarted timer replaces it when stopped, and a restore of another
person's session or of an id an entry has starts nothing. Web tests cover the
restore, the cached lists it edits, the fallback, and the compensation.

## Prior art

- #11237: a recovery step must reverse every change made before the failure;
  Undo now removes the restored session along with the restarted timer.
- #11993: decide from the server's reply, not a rendered snapshot; Undo plans
  the session from the span the start returned.
- #12885: a stop under half a minute logs nothing and leaves the session, so
  only a stop that saved an entry returns a session to restore.
