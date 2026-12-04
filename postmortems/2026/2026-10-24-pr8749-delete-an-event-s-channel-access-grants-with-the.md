---
pr: 8749
title: "fix(calendar): delete an event's channel access grants with the event"
date: 2026-10-24
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/channel_grants.rs"
  - "crates/macro_db_client/migrations/20261024085045_calendar_event_channel_grant_cleanup.sql"
  - "crates/macro_db_client/migrations/20261024085050_delete_orphaned_calendar_event_grants.sql"
  - "docs/guides/add-entity.md"
severity: user-facing
source: backfilled
---

# fix(calendar): delete an event's channel access grants with the event

[#8749](https://github.com/macro-inc/macro/pull/8749), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

Sharing a calendar event into a channel (posting its mention, or the agent's ShareWithChannel) writes an `entity_access` row with source type `channel` on the sharer's copy. Nothing removed that row when the copy went away, so grants piled up: 55 of the 58 calendar-event grants on dev named an event row that no longer exists, and every one of them was a channel grant. Readers (entity access, mention previews, .ics export, search, meeting notes) join the event row first and skip cancelled or hidden events, so nothing leaked; the rows were dead weight.

Reproduced on dev before this change: an event shared into the Gab–gabtest3 DM and then deleted through Macro, and a second one deleted in Google Calendar by its organizer, both lost their event rows within seconds while their grants stayed. gabtest3's chips showed `Deleted` on desktop and phone either way.

## Fix

A calendar event row disappears in several places, none of which knew about grants:

```
delete through Macro ───────┐
Google tombstone / removal ─┤
Outlook removal ────────────┼─> restore_best_source_or_delete ─> DELETE calendar_events
disabled calendar ──────────┘
inbox removed ── email_links ON DELETE CASCADE ─────────────────> DELETE calendar_events
                                                                       │
                                     calendar_event_entity_access_cleanup (AFTER DELETE)
                                                                       │
                                     DELETE entity_access WHERE entity_type = 'calendar_event'
                                                              AND entity_id = OLD.id
```

So the cleanup lives on the row, as an `AFTER DELETE` trigger, which is the precedent `docs/guides/add-entity.md` prescribes and `forms`, `crm_pipeline_entities`, `call_entities` and `database_entities` already follow. The inbox cascade is the reason it can't live in `calendar_events`' Rust code: that delete happens in the email/auth services, through Postgres.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
