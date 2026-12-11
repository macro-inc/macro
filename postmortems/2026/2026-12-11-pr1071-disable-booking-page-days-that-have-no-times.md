---
pr: 1071
title: "fix(scheduling): disable booking page days that have no times"
date: 2026-12-11
area: "scheduling"
crates:
  - "apps/docs"
  - "apps/web"
  - "calendar_scheduling"
paths:
  - "Cargo.lock"
  - "apps/docs/product/booking-links.mdx"
  - "apps/web/src/features/block-form/tests/mock-context.ts"
  - "apps/web/src/features/scheduling/components/booking-picker.test.tsx"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "apps/web/src/features/scheduling/core/types.ts"
  - "apps/web/src/features/scheduling/primitives/booking-flow.test.ts"
  - "apps/web/src/features/scheduling/primitives/booking-flow.ts"
  - "apps/web/src/features/scheduling/queries/keys.ts"
  - "apps/web/src/features/scheduling/queries/public.ts"
  - "apps/web/src/lib/i18n/locales/en/booking-page.ts"
  - "apps/web/src/lib/service-clients/service-email/scheduling.ts"
  - "crates/calendar/calendar_scheduling/README.md"
  - "crates/calendar/calendar_scheduling/core/Cargo.toml"
  - "crates/calendar/calendar_scheduling/core/src/availability.rs"
  - "crates/calendar/calendar_scheduling/core/src/models.rs"
  - "crates/calendar/calendar_scheduling/core/src/service.rs"
  - "crates/calendar/calendar_scheduling/core/src/service/available_days.rs"
  - "crates/calendar/calendar_scheduling/core/src/service/test.rs"
  - "crates/calendar/calendar_scheduling/core/src/service/test/available_days.rs"
  - "crates/calendar/calendar_scheduling/inbound/src/router.rs"
  - "crates/calendar/calendar_scheduling/inbound/src/router/test.rs"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-11-pr1071-disable-booking-page-days-that-have-no-times.md"
severity: user-facing
source: written
---

# fix(scheduling): disable booking page days that have no times

[#1071](https://github.com/macro-inc/macro-internal/pull/1071).

## Symptom

A booking page's month grid let visitors pick every date from today on: days outside the link's schedule, inside the minimum notice, past the booking horizon, or fully busy. Picking one showed "No times" only after its times loaded, and the page opened on no day at all.

## Root cause

The grid's only rule was `dateKey(day) < today()`. The backend answered availability one day at a time (`slots_in_zone`), and the page read it only for the day picked, so nothing told the grid which days had times. Reading 42 days of slots would have spent 42 units of the public availability budget and read each host's busy time 42 times.

## Fix

A public `days` route answers which of up to 42 visitor dates have a start time, for one budget unit and one busy read per host, through the same rules as the slots (link checks, daily limit and team hosts' own hours extracted into shared helpers). The booking flow owns the shown month and its days; the picker disables days without times, opens on the first day with times (in a later month if needed), and says when a month has none with a Go to for the next month that has some. A month whose days can't be read (any error, including a 404 while the web app is ahead of the backend, or the busy read's occurrence guard) offers every day from today as before, each reading its own times, so a failing month read never blocks booking.

## How it was found

Reported from a customer's booking link with a Monday to Thursday schedule, where Fridays and weekends looked bookable.

## Prevention

Core tests cover a Monday to Thursday schedule from one busy read, notice and horizon, a collective link with one busy host, a host zone different from the visitor's, a daylight-saving change, and a daily limit; a router test covers the route, its 42-day limit and its one budget unit. Web tests cover disabled days, opening on the first day with times (and in the next month), an empty month's Go to, keyboard skipping and Enter, Page Down into an empty month, and a month refused with 404 or 503 that still offers its days and loads a picked day's times.

## Prior art

- [macro#13392](https://github.com/macro-inc/macro/pull/13392): a day's times retry transient failures and offer Try again; a month's days are read once and fall back to offering every day, since that fallback still books.
- [macro#13539](https://github.com/macro-inc/macro/pull/13539): the month is one Tab stop through corvu's controlled `focusedDay`; the Tab stop now moves onto a day with times once a month's days arrive.
- [macro#13612](https://github.com/macro-inc/macro/pull/13612): content that unmounts under the keyboard needs an explicit focus target; Page Down into a month without times leaves the keyboard on Next month, and into one that can't be read gives it back to the day it reached.
- [macro#13714](https://github.com/macro-inc/macro/pull/13714): booking page controls take 44px on a phone; the new Go to button uses the same size.
- [#801](https://github.com/macro-inc/macro-internal/pull/801): hosts' busy time is read in their own time zone; the month read walks the schedule's own dates for the same reason.
