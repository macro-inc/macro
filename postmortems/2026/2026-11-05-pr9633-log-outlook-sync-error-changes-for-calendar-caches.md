---
pr: 9633
title: "fix(calendar): log Outlook sync error changes for calendar caches"
date: 2026-11-05
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
paths:
  - ".sqlx/query-1efb2374db84fd648f2f43e00ca122eecab96b69a7bc0128e920a2b467c21da1.json"
  - ".sqlx/query-599a42d00923771e0fb8a6a36d845dba18b117b256392e6ad5b28c9f5ac143d4.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/changes.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/macro_db_client/migrations/20261105002046_log_outlook_calendars_for_their_sync_error.sql"
severity: user-facing
source: backfilled
---

# fix(calendar): log Outlook sync error changes for calendar caches

[#9633](https://github.com/macro-inc/macro/pull/9633), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

With the GraphQL calendar cache, an Outlook calendar kept showing "Microsoft could not synchronize this calendar" after its sync recovered: on the calendar's status card, the sidebar warning icon and Settings, through reloads. The server already answered `syncError: null`. The cache reads the calendar list once (`staleTime: Infinity`) and refreshes a calendar only when the change log lists an `UpsertCalendar` for it. Google's sync logs one when a calendar's shown error appears, is reworded or clears (gated by `visible_calendar_sync_error_tx`). The Outlook sync logged none, so a cached client never cleared an Outlook error and never saw a new one. The REST path polls `/calendar/calendars` every 30 s when an Outlook calendar exists, so clients without the cache were not affected.

## Fix

Same rule as Google, applied where the Outlook sync writes the error:

```
fail_outlook_calendar (event calendar)    shown before?  shown after?   log
  failure crosses the threshold (3)         no             yes            UpsertCalendar
  failure with a new message                yes (old)      yes (new)      UpsertCalendar
  repeat of the shown message               yes            yes (same)     -
finish checkpoint (last page of a round)
  clears a shown error                      yes            no             UpsertCalendar
  routine round, or an error never shown    no             no             -
```

Caches that already missed a change (the server reads NULL, so no later round sees a transition) are corrected by a one-time migration that logs an `UpsertCalendar` for every visible Outlook calendar. The client treats any listed calendar as a reason to refetch its calendar list, so the next delta (start, focus, reconnect) heals the stale badge without clearing site data. This follows the precedent of `20261026184741_log_events_organized_by_a_writable_calendar.sql`, which logged affected events so caches refetched their capabilities. Google has no equivalent recovery because it logged these transitions from the start.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
