---
pr: 11185
title: "fix(calendar): stop Outlook sync blanking teammates' out-of-office rows"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
  - "macro_db_client"
paths:
  - ".sqlx/query-dc6645a829c85f9b18cdf7eb47a0c37ed358c11f4604d560eece5c00c9cad8d0.json"
  - ".sqlx/query-ec5e2eb48cc4c47763914c9344cf986755d5a3c590205a0674f405335ff63528.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs"
  - "crates/macro_db_client/migrations/20261118010438_calendar_projection_team_ooo_hint.sql"
  - "docs/design/calendar-team-sharing.md"
severity: user-facing
source: backfilled
---

# fix(calendar): stop Outlook sync blanking teammates' out-of-office rows

[#11185](https://github.com/macro-inc/macro/pull/11185), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A calendar refresh that says teammates' out-of-office rows may have changed (`team_ooo_changed: true`) makes every open calendar drop those rows from the grid and show loading placeholders in the "Team out of office" sidebar list until the refetch lands. Since #9349, Google sync raises the hint only when a change touches an out-of-office source. Outlook still raised it for everything:

- The projection relay sends one refresh per committed Outlook event revision, always with `true`.
- Every account discovery (every five minutes per account) sent one with `true` too, even when nothing changed.

A first import writes one revision per event, and since #11155 eight claim loops run at once, so teammates' overlays switched between placeholders and data several times a second. On the dev environment, turning one Outlook calendar off and on sent 126 `true` refreshes in under a minute, one per deleted and re-created event, and the discoveries afterwards kept sending one every few minutes.

## Fix

```
change to an Outlook calendar_events row (sync, Macro edit, disable, inbox removal)
  └─ trigger calendar_outlook_projection_changed
       └─ calendar_projection_outbox, one row per event
            team_ooo_changed = old event_type = 'out_of_office'
                            OR new event_type = 'out_of_office'
                            OR the hint the waiting revision already carries
  └─ CalendarProjectionRelay
       └─ calendar_changed(owner, link, row.team_ooo_changed)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
