---
pr: 11244
title: "fix(calendar): refresh Outlook viewers when a sync error badge changes"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): refresh Outlook viewers when a sync error badge changes

[#11244](https://github.com/macro-inc/macro/pull/11244), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

An Outlook calendar that keeps failing to sync gets a sync error badge once it passes `CALENDAR_SYNC_FAILURE_BADGE_THRESHOLD` failures. The failure path wrote the badge and its change-log entry but sent no refresh, so open clients saw the badge only on their next poll or reload. The round that cleared the badge was just as quiet.

## Fix

- `fail_outlook_calendar` now returns whether the failure showed or reworded the badge. That is the same condition that already writes the `UpsertCalendar` change-log entry (`failure_changes_sync_error_badge`). A stale lease that the fence rejects returns `false`.
- `OutlookCheckpoint::RoundFinished` carries `cleared_sync_error`: the round cleared a badge the calendar showed (`visible_calendar_sync_error_tx` before the clear).
- `OutlookCalendarSync::run_once` refreshes the account's viewers on either, with `team_ooo_changed` raised (`OutlookCalendarsChange::SYNC_ERROR_BADGE`). The team overlay leaves out a calendar with a sync error, so the change is uncertain for teammates too. The failed claim's error still returns to the loop as before, and discovery refreshes are unchanged.
- Docs: `crates/calendar_events/AGENTS.md`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
