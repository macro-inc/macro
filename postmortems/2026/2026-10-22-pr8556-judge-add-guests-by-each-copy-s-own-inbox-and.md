---
pr: 8556
title: "fix(calendar): judge Add guests by each copy's own inbox and provider"
date: 2026-10-22
area: "calendar"
crates:
  - "calendar_events"
  - "docs"
  - "email_api_client"
  - "graphql_calendar"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - ".sqlx/query-1e940847546512da10cc8270591d9eb83caba353443c96fcfab9f37f9d33b0aa.json"
  - ".sqlx/query-4bc9261979cc9d7efd0c2caa7a09cbb0748f5386de237ae04df72e73e594995a.json"
  - "apps/docs/AI/mcp/tools/update-calendar-event.mdx"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/acting.rs"
  - "crates/calendar_events/src/domain/acting/test.rs"
  - "crates/calendar_events/src/domain/capabilities.rs"
  - "crates/calendar_events/src/domain/capabilities/test.rs"
  - "crates/calendar_events/src/domain/changes.rs"
  - "crates/calendar_events/src/domain/changes/test.rs"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/invite.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/mutations/test/invite.rs"
  - "crates/calendar_events/src/domain/mutations/test/replacement.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/update_calendar_event.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/changes.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/invite.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
  - "crates/graphql_calendar/src/mutation.rs"
  - "docs/agent-guide/calendar.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/InviteCalendarEventGuestsErrors.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
severity: user-facing
source: backfilled
---

# fix(calendar): judge Add guests by each copy's own inbox and provider

[#8556](https://github.com/macro-inc/macro/pull/8556), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

On dev, a throwaway event organized by user@example.com that also invited Gab's Outlook inbox showed twice, as a Google copy and an Outlook copy, and both offered Add guests. The Outlook send failed with "Microsoft Graph has no partial attendee write". Two causes combined:

- `ViewerCapabilities` treated the viewer as organizer whenever any of their connected inboxes organized the event, not the inbox that owns the copy. So the Outlook guest copy reported organizer rights, and so did user@example.com's Google guest copy of a gabtest1 event.
- The capability model ignored the provider, while the Outlook adapter refused every guest addition, even from the organizer.

## Fix

Each connected inbox syncs its own copy of an event (an entity keyed by owner, source link and iCal UID), and every write to a copy goes out through that inbox's grant. The viewer now relates to a copy only through that inbox, the way the email invitation resolver already picks its responding address:

```
viewer's inboxes: gab@ (Google), gabtest1@ (Google), gab@macro420 (Outlook)
event organized by gabtest1@, inviting gab@ and gab@macro420

copy              acts as         viewerCan
gabtest1@ copy    gabtest1@       everything (organizer)
gab@ copy         gab@            Google guest: follows the guest policy
gab@macro420 copy gab@macro420    Outlook guest: rsvp only
```

An Outlook organizer adds guests the same way a Google one does: Graph has no attendee-side write, so the invite reads the event fresh, keeps every attendee Graph returned (answers included), appends the new guests and patches `attendees` alone with the event's etag. Graph sends the meeting request only to the attendees that changed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
