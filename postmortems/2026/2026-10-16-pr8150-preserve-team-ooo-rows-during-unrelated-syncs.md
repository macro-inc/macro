---
pr: 8150
title: "fix(calendar): preserve team ooo rows during unrelated syncs"
date: 2026-10-16
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
  - "email_service"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/sync.ts"
  - "apps/web/src/lib/queries/calendar/team-cache.ts"
  - "apps/web/src/lib/queries/calendar/team-ooo.ts"
  - "apps/web/src/lib/queries/calendar/tests/sync.test.ts"
  - "apps/web/src/lib/queries/calendar/tests/team-cache.test.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/refreshCalendarEventOneOf.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/refreshCalendarEventOneOfThree.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/models/test.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/team_refresh.rs"
  - "docs/agent-guide/calendar.md"
  - "docs/design/calendar-team-sharing.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/src/calendar_backfill.rs"
  - "services/calendar_service/src/calendar_refresh.rs"
  - "services/calendar_service/src/pubsub_util.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/calendar_refresh.rs"
  - "services/email_service/src/pubsub/util.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): preserve team ooo rows during unrelated syncs

[#8150](https://github.com/macro-inc/macro/pull/8150), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

Ordinary calendar syncs reset the Team OOO cache, flashing skeletons and closing open details even when only unrelated meetings changed. The same reset is necessary when visibility may have been revoked, so retaining stale data for every refresh would expose withdrawn titles.

## Fix

Persisted source writes and backfill reports carry a conservative `team_ooo_changed` hint through inbox and teammate refresh notifications. Only an explicit `false` lets the frontend refetch OOO data in the background. OOO edits, privacy/type transitions, sharing changes, calendar metadata changes, cancellations, retirements, failures, and legacy or malformed hints retain immediate clearing.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/tests/sync.test.ts`
- `apps/web/src/lib/queries/calendar/tests/team-cache.test.ts`

## Prior art

_not recorded_
