---
pr: 13468
title: "fix(calendar): list a teammate's repeating time off once"
date: 2026-12-04
area: "calendar"
crates:
  - "calendar_events"
  - "web"
  - "sdk"
paths:
  - ".sqlx/query-78cc9d60c67aab67e3084408015e543b9abc4ee8716ab68991e4d3561b983fe2.json"
  - ".sqlx/query-9261ce33def20973c8e2a7628f91df3ac1b06afd85f76b1cf33f51559664826f.json"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar/browser-test/team-ooo.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/team-ooo.tsx"
  - "apps/web/src/features/calendar/core/team-ooo-rows.test.ts"
  - "apps/web/src/features/calendar/core/team-ooo-rows.ts"
  - "apps/web/src/features/calendar/hooks/use-team-ooo.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/teamOutOfOfficeItem.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/inbound/axum_router.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg_team/ooo.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: written
---

# fix(calendar): list a teammate's repeating time off once

[#13468](https://github.com/macro-inc/macro/pull/13468), opened 2026-12-03.

## Symptom

The Calendars sidebar's Team out of office list showed every occurrence of a
teammate's repeating time off as its own row. A weekly day off took a row per
week of the list's window and pushed one-off absences past its ten-row cap.

## Root cause

The team out-of-office endpoint (`list_team_out_of_office`, `pg_team/ooo.rs`)
returned materialized occurrences without their series' recurrence rule, so
the web app could not tell occurrences of one series from separate absences,
and the list kept one row per occurrence.

## Fix

Each item now carries the series' `recurrenceLines`, read from the event row's
typed column. The list folds a series with a rule into one row at its soonest
occurrence, keyed by owner and event so it stays mounted, labelled with how it
repeats; the row moves on to the next occurrence once one ends. A response
without the field still lists every occurrence, so the web app can go live
first.

## How it was found

Filed as a product task; the cause came from reading the endpoint and the
list.

## Prevention

`team-ooo-rows.test.ts` covers the grouping. The calendar browser suite's
team out-of-office tests cover a weekly series as one row, a response without
the field, and the row moving on once an occurrence ends; that test waits for
each refresh to land before advancing the clock, so the team data's
one-minute lease never runs out under a slow machine. A storage test covers
the query's recurrence lines.

## Prior art

- [#8152](https://github.com/macro-inc/macro/pull/8152): rows are keyed so the
  30-second refresh updates them in place and an open card stays anchored; a
  series row's key has to survive refreshes and the move to its next
  occurrence.
- [#9199](https://github.com/macro-inc/macro/pull/9199): a row click focuses
  the occurrence the row shows, so a series row hands over its next one.
- [#9194](https://github.com/macro-inc/macro/pull/9194): the ten-row cap and
  "+N more" count rows, so grouping happens before the cap.
