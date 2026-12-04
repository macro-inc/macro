---
pr: 9263
title: "fix(calendar): keep open join requests current when answered elsewhere"
date: 2026-10-31
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
  - "email_api_client"
  - "email_service"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/EventJoinRequests.test.tsx"
  - "apps/web/src/features/calendar-view/components/EventJoinRequests.tsx"
  - "apps/web/src/lib/queries/calendar/join-requests.ts"
  - "apps/web/src/lib/queries/calendar/sync.ts"
  - "apps/web/src/lib/queries/calendar/tests/sync.test.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/refreshCalendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/refreshCalendarEventOneOfFive.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/refreshCalendarEventOneOfFiveEvent.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations/join.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/mutations/test/join.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/mutations.rs"
  - "docs/agent-guide/calendar.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/RefreshCalendarEvent.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "services/calendar_service/src/calendar_refresh.rs"
  - "services/calendar_service/src/pubsub_util.rs"
  - "services/email_service/src/calendar_refresh.rs"
  - "services/email_service/src/pubsub/util.rs"
severity: user-facing
source: enriched
---

# fix(calendar): keep open join requests current when answered elsewhere

[#9263](https://github.com/macro-inc/macro/pull/9263), merged 2026-10-31.

## Symptom

An open event card could keep showing an already answered join request. Acting on the stale row could produce a misleading toast.

## Root cause

Declines sent no provider refresh, and acceptance refreshed before the answer was stored. The notification deletion did not reach every viewer.

## Fix

Emit refresh events after storing the answer for inbox viewers and the requester. In `EventJoinRequests.tsx`, compare the returned state with the attempted decision before showing success.

## How it was found

_not recorded_

## Prevention

Cover refresh and answered state in `EventJoinRequests.test.tsx`, calendar `sync.test.ts`, and `crates/calendar_events/src/domain/mutations/test/join.rs`.

## Prior art

None found.
