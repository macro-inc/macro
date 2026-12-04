---
pr: 7820
title: "fix(calendar): only show the Now badge for real meetings"
date: 2026-10-09
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/queries/use-next-meeting-badge.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/features/meetings/core/next-meeting-badge.test.ts"
  - "apps/web/src/features/meetings/core/next-meeting-badge.ts"
  - "apps/web/src/features/meetings/core/upcoming-calendar-events.test.ts"
  - "apps/web/src/features/meetings/core/upcoming-calendar-events.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): only show the Now badge for real meetings

[#7820](https://github.com/macro-inc/macro/pull/7820), merged 2026-10-09.

## Symptom

The calendar button on the sidebar rail showed a **Now** badge with no meeting in progress. `nextMeetingBadge` counted every timed entry on the agenda: out-of-office blocks, focus time, events marked "free", Gmail-generated reservations (flights, hotel stays), and solo blocks with no guests. A long timed out-of-office or hotel entry could keep "Now" lit for days.

## Root cause

_not recorded_

## Fix

- `CalendarEvent` now carries the event's `transparency` (free/busy), which the occurrence API already returned but was never mapped.
- `UpcomingCalendarEvent` gets an `isMeeting` flag from `isMeetingEvent`. An event counts as a meeting only if all of these hold:
  - it is a regular event type, not out of office, focus time, working location, birthday, or a Gmail reservation;
  - it shows the viewer as busy, not free;
  - it has a call link or someone other than the viewer invited.
- The badge ignores non-meetings for both **Now** and the `Nm` countdown. The calendar view's agenda list is unchanged and still shows every entry.

## How it was found

_not recorded_

## Prevention

- New unit tests for `isMeetingEvent` and the badge, plus a query-level assertion that out-of-office and link-less solo entries are flagged as non-meetings.
- `bun run test` passes for the meetings, calendar and sidebar-next suites (515 tests) and the other suites that map calendar events (521 tests).
- `bun run check` passes (type check, schema checks, Biome).
- Not verified in a browser: I don't have the reporter's calendar data, and `just` isn't installed on this VM, so `just check` didn't run.


<div><a href="https://cursor.com/agents/bc-177573eb-7f53-4044-9bf0-fb56e0dee6bf?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-177573eb-7f53-4044-9bf0-fb56e0dee6bf&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
