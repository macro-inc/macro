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
source: enriched
---

# fix(calendar): preserve team ooo rows during unrelated syncs

[#8150](https://github.com/macro-inc/macro/pull/8150), merged 2026-10-16.

## Symptom

Unrelated calendar syncs flashed loading placeholders in Team OOO and could close open details.

## Root cause

Every refresh reset the team out-of-office query, with no signal to distinguish unrelated updates from changes that could revoke visibility.

## Fix

Carry `team_ooo_changed` from storage and sync outcomes into refresh notifications. In `calendar/team-cache.ts`, refetch in the background only on explicit false, and clear cached teammate data when visibility may have changed.

## How it was found

_not recorded_

## Prevention

`queries/calendar/tests/team-cache.test.ts` and `sync.test.ts` cover invalidation versus reset. `calendar_events/src/outbound/pg/test/team_refresh.rs` covers the persistence hint.

## Prior art

None found.
