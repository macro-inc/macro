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
source: enriched
---

# fix(time-tracking): log nothing for a timer stopped under half a minute

[#12885](https://github.com/macro-inc/macro/pull/12885), merged 2026-12-02.

## Symptom

Starting and stopping a timer a few seconds later could log a one-minute entry.

## Root cause

`finish_timer` applied a minimum of one minute after rounding elapsed time.

## Fix

The domain discards a timer when its elapsed time rounds to zero and returns no entry. Web displays use the same rounded duration, preserving the existing rounding from 30 seconds upward.

## How it was found

_not recorded_

## Prevention

`crates/time_tracking/src/domain/models/test.rs` and `apps/web/src/features/time-tracking/core/timer-clock.test.ts` cover the threshold, and the timer action tests cover discards.

## Prior art

None found.
