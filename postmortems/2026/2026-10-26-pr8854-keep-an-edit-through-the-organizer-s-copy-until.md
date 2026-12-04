---
pr: 8854
title: "fix(calendar): keep an edit through the organizer's copy until Google carries it to the invitation"
date: 2026-10-26
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
paths:
  - ".sqlx/query-1f31de67de85f367d32a920725f87d7fd989f758e63107b4aafd9a2bcc97a87c.json"
  - ".sqlx/query-8f9c0f8f96a13eb9359f3d138afff1d55b4ade3672cd91c6cf915fba01351aa8.json"
  - ".sqlx/query-9ec1148c97987fb75e99f5b987f2c91ed108eed79d4941673cf04ee314b7a393.json"
  - ".sqlx/query-b36c119013aeae33ffcc6a71d8900b07604ade59b1f59fc8d5c30b1ef5fd25a3.json"
  - ".sqlx/query-bcf6ec578621b7502055b023c6312a4073c30a4a4e91bc050dc46d2bd47a2c87.json"
  - ".sqlx/query-cf092844dd9549bef761a4e47609b3cd5b166047fd7cab43dcad0cc9b536097e.json"
  - ".sqlx/query-d6628ccd51d8ea650b8236fde30efc7ded53259dc388232b83a12150cdf7b819.json"
  - ".sqlx/query-ef042963b65b41dcbca15877481f372288c733fde78133298dcf5030a49771a5.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/mutations/organizer_copy.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/mutations/test/organizer_copy.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test/organizer_calendar.rs"
  - "crates/macro_db_client/migrations/20261026194846_calendar_events_content_updated_at.sql"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep an edit through the organizer's copy until Google carries it to the invitation

[#8854](https://github.com/macro-inc/macro/pull/8854), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This follows the rule the schedule already has: "a user edit through another copy lands when it is at least as fresh, and the canonical copy takes it back once it is at least as fresh."

- **Persistence (`outbound/pg.rs`).** A new nullable `calendar_events.content_updated_at` stores the provider stamp of a user edit written through the organizer's copy. It is the Google source on the calendar the meeting names as organizer that the inbox can write, found the same way `guest_policy::align_with_organizer` and `organizer_copy_calendar_id` find it.
  - Such an edit writes the meeting's title, description, location and visibility to the entity, if it is at least as fresh as the last content.
  - Its schedule write covers the whole schedule, guests, organizer and conference included, not just the time shape another copy writes.
  - The canonical copy keeps writing its own fields (reminders, availability, read-only, sequence). It retakes the meeting content, and clears the stamp, only once it is at least as fresh. Until then it doesn't write the schedule either, even if it is new to Macro or advanced its sequence, so the edit's guests stay. `upsert_event`'s span records the outcome as `meeting_content`.
  - The retirement path (`apply_canonical_projection`) applies the same guard.
- **Read path.** `fetch_source_contents` serves every copy older than a pending edit with the edit's meeting content, since the web shows the first shown copy's title rather than the entity's. GraphQL and REST both read through it.
- **Response (`mutations/organizer_copy.rs`).** When the addressed copy is older than the organizer's write, the response takes the meeting's content, schedule and guests from the organizer copy's echo, then marks the viewer again. The addressed copy's own reminders and availability are now written before the organizer's copy rather than after. Otherwise that later and stale echo would be the fresher write and would take the content back.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
