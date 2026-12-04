---
pr: 8830
title: "fix(calendar): let a secondary calendar's owner edit the events made on it"
date: 2026-10-26
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
  - "web"
paths:
  - ".sqlx/query-1e940847546512da10cc8270591d9eb83caba353443c96fcfab9f37f9d33b0aa.json"
  - ".sqlx/query-26673e0c63c49bdcc93d0413bebfb6e68ee2e7bfe58f59a932329a11f23cfdfe.json"
  - ".sqlx/query-41c9b8b64954e28433337d9dcd878574dd0f831c81b7c5110b5f17fdb5cdca41.json"
  - ".sqlx/query-4516dcc374f177843056362d6ee78825fcd40ce8c536c97013ca815287a5c5c9.json"
  - ".sqlx/query-662d6d7de2b8ad270d128647bc46d1ea423d1991e14273f9fb7b92f41285ddc1.json"
  - ".sqlx/query-6a3169c9f261fe5c96f383935a87309bf4ee6dffc35917ec7110dd286a33c174.json"
  - ".sqlx/query-dbcdf16f753763951eb5fa555659dc7531c2cd4ee05941e1ce47f75f03d50e92.json"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/acting.rs"
  - "crates/calendar_events/src/domain/acting/test.rs"
  - "crates/calendar_events/src/domain/capabilities.rs"
  - "crates/calendar_events/src/domain/capabilities/test.rs"
  - "crates/calendar_events/src/domain/changes/test.rs"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/copy_writes.rs"
  - "crates/calendar_events/src/domain/mutations/invite.rs"
  - "crates/calendar_events/src/domain/mutations/organizer_copy.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/mutations/test/guest_policy.rs"
  - "crates/calendar_events/src/domain/mutations/test/invite.rs"
  - "crates/calendar_events/src/domain/mutations/test/join.rs"
  - "crates/calendar_events/src/domain/mutations/test/organizer_copy.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/providers.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/organizer_calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): let a secondary calendar's owner edit the events made on it

[#8830](https://github.com/macro-inc/macro/pull/8830), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

A customer who creates events in Macro on one of their other Google calendars can't edit them afterwards: event details say "Only the organizer can change this event.", offer only Yes/Maybe/No, and Google shows the event twice.

Google names the calendar an event is made on as its organizer, so an event on a secondary calendar is organized by `c_…@group.calendar.google.com`, not by the user's address. Two older choices collide with that:

- Since #8477 and #8556, `ViewerCapabilities` counts the viewer as organizer only when the organizer email equals the copy's inbox address, and since #8557 the composer and `update_event` enforce `editDetails`.
- Since #5891, every event Macro creates lists the inbox's address as an accepted guest. On a secondary calendar that address is a plain guest, so Google also invites the user's primary calendar: two blocks in Google. Macro merges both copies into one event, and that invitation, a guest copy, becomes its canonical copy.

Reproduced on dev with a test account's new secondary calendar: the stored organizer is the calendar id, the primary calendar's invitation synced six seconds after the create, and the composer locks.

## Fix

```
event made on "Personal" (user@example.com), listing me@ as a guest

  Macro event (one entity per inbox)
  ├─ copy on primary  me@      invitation, canonical   ← web addresses this one
  └─ copy on Personal          organizer's own copy

  viewerCan:  organizer = me@  or a calendar me@ can write   → organizer
  edit / guests / guest policy / delete ──▶ organizer's copy, then read the invitation back
  reminders / availability / RSVP ───────▶ the invitation itself
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/hooks/use-event-editor.test.ts`

## Prior art

_not recorded_
