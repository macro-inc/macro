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
source: enriched
---

# fix(calendar): delete an event's channel access grants with the event

[#8749](https://github.com/macro-inc/macro/pull/8749), merged 2026-10-24.

## Symptom

Deleting a calendar event copy left its channel access grant behind.

## Root cause

Sharing created a grant for the sharer's event row, but deleting the row did not remove its grants.

## Fix

`crates/macro_db_client/migrations/20261024085045_calendar_event_channel_grant_cleanup.sql` adds an after-delete trigger that cleans up access rows and removes existing orphans. Cleanup follows the event row regardless of which deletion path removed it.

## How it was found

Development reproduction found grants remaining after both an in-app deletion and an organizer's provider deletion.

## Prevention

`crates/calendar_events/src/outbound/pg/test/channel_grants.rs` adds coverage for grant cleanup when a shared event copy disappears.

## Prior art

None found.
