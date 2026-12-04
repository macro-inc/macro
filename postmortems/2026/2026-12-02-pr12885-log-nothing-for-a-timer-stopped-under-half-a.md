---
pr: 12885
title: "fix(time-tracking): log nothing for a timer stopped under half a minute"
date: 2026-12-02
area: "time-tracking"
crates:
  - "graphql_time_tracking"
  - "sdk"
  - "time_tracking"
  - "web"
paths:
  - "apps/web/src/features/time-tracking/components/over-limit-dialog.test.tsx"
  - "apps/web/src/features/time-tracking/components/over-limit-dialog.tsx"
  - "apps/web/src/features/time-tracking/core/timer-clock.test.ts"
  - "apps/web/src/features/time-tracking/core/timer-clock.ts"
  - "apps/web/src/features/time-tracking/queries/timer.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-lost-reply.test.ts"
  - "apps/web/src/lib/i18n/locales/en/time-tracking.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/stoppedTimer.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/graphql_time_tracking/src/mutation.rs"
  - "crates/graphql_time_tracking/src/objects.rs"
  - "crates/time_tracking/src/domain/models.rs"
  - "crates/time_tracking/src/domain/models/test.rs"
  - "crates/time_tracking/src/domain/ports.rs"
  - "crates/time_tracking/src/domain/service.rs"
  - "crates/time_tracking/src/domain/service/test.rs"
  - "crates/time_tracking/src/inbound/axum_router.rs"
  - "crates/time_tracking/src/outbound/pg_time_repo.rs"
  - "crates/time_tracking/src/outbound/pg_time_repo/test.rs"
  - "crates/time_tracking/src/test_support.rs"
  - "docs/agent-guide/tasks.md"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/tasks/task.ts"
  - "packages/sdk/src/entities/time/namespace.ts"
  - "packages/sdk/src/entities/time/task-time.ts"
  - "packages/sdk/src/entities/time/timer.ts"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(time-tracking): log nothing for a timer stopped under half a minute

[#12885](https://github.com/macro-inc/macro/pull/12885), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A timer started and stopped a few seconds later logged a one-minute entry: a stopped timer's length was rounded to the nearest minute with a floor of one minute.

## Fix

- `finish_timer` drops the floor and returns no entry when the span rounds to no time (under 30 seconds). From 30 seconds on, rounding is unchanged: 30 s and 89 s log 1 minute, 90 s logs 2.
- A stop that saves nothing removes the timer through the existing discard write and returns no entry, the result a discarded timer already gets, so the REST, GraphQL and SDK shapes do not change. A replayed stop of that timer also returns none. The discard write now reports whether it removed the timer: when another device ended it first (say, saving it at 30 seconds or more), the stop returns what that device saved, as it did before.
- Starting a timer over one that ran under 30 seconds drops it in the same transaction: the repository's `start_timer` takes `PreviousTimer::Stop(entry)` or `PreviousTimer::Drop(timer_id)` instead of an optional entry.
- Web: a stop with no entry toasts "Nothing logged on <task>: under 30 seconds" when the count shown at the press rounds to no time (the server's rounding, `loggedMinutes`), and the existing "This timer was already discarded" otherwise. A switch away from a short timer shows no toast: nothing was saved, so there is nothing to undo. The over-limit dialog rounds a stated stop time the same way and refuses one that rounds to no time instead of hinting "1m".
- The generated API copies (OpenAPI, SDK spec and types, zod, `schema.graphql`) change only in the descriptions of stop and start.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/time-tracking/components/over-limit-dialog.test.tsx`
- `apps/web/src/features/time-tracking/core/timer-clock.test.ts`
- `apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts`
- `apps/web/src/features/time-tracking/views/shared/timer-lost-reply.test.ts`
- `crates/time_tracking/src/test_support.rs`

## Prior art

_not recorded_
