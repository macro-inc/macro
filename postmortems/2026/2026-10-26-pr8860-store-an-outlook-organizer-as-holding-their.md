---
pr: 8860
title: "fix(calendar): store an Outlook organizer as holding their meeting"
date: 2026-10-26
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
  - "macro_db_client"
paths:
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/normalize.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
  - "crates/macro_db_client/migrations/20261026191007_outlook_organizers_hold_their_meetings.sql"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): store an Outlook organizer as holding their meeting

[#8860](https://github.com/macro-inc/macro/pull/8860), merged 2026-10-26.

## Symptom

An Outlook meeting could show its own organizer as unanswered, including immediately after creation.

## Root cause

The Outlook normalizer mapped the organizer's unanswered response from Graph to `needs_action` even when the organizer held the meeting.

## Fix

`outlook/calendar/normalize.rs` treats an unanswered organizer as accepted and preserves explicit responses. `20261026191007_outlook_organizers_hold_their_meetings.sql` repairs stored organizer rows.

## How it was found

_not recorded_

## Prevention

`email_api_client/src/outbound/outlook/calendar/test.rs` covers a newly created meeting, and `calendar_events/src/outbound/pg/test/outlook.rs` covers the stored data repair.

## Prior art

None found.
