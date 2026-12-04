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
source: backfilled
---

# fix(calendar): keep open join requests current when answered elsewhere

[#9263](https://github.com/macro-inc/macro/pull/9263), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

When a join request was answered somewhere else (by a delegate, through the API, or in another window), open event details kept listing it with live `Add as guest` and `Decline`, because nothing told the list. A decline writes nothing to the provider, so it sent no refresh at all, and an acceptance's only refresh left with the invite, before the answer was stored. The notification delete reaches only a sharer who still holds a notification, never a delegate reading the same list. The requester's card had the same gap after a decline.

Pressing `Decline` on such a row was safe, since the request stayed accepted, but the toast read the returned status alone and reported an invitation the user had just tried to refuse.

## Fix

```
answer stored
 ├─ calendar_changed ───────▶ refresh_calendar {synced} ───────────────────▶ inbox owner + delegates
 │                                                                            └─ refetch open request lists
 └─ join_request_answered ──▶ refresh_calendar {join_request_answered, event_id} ──▶ requester
                                                                              └─ refetch that event's previews
```

The server's answer contract is unchanged: a request that is no longer pending comes back as it stands. The client now compares the returned status with the decision it sent, so a status other than the decision means another answer got there first. An acceptance can still overrule a decline that lands while its invitation is being written; that returns `accepted`, and it is reported as the invitation it is.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/EventJoinRequests.test.tsx`
- `apps/web/src/lib/queries/calendar/tests/sync.test.ts`

## Prior art

_not recorded_
