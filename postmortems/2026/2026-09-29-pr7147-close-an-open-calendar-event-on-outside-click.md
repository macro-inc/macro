---
pr: 7147
title: "fix(web): close an open calendar event on outside click"
date: 2026-09-29
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar/utils/open-event-outside-press.test.ts"
  - "apps/web/src/features/calendar/utils/open-event-outside-press.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(web): close an open calendar event on outside click

[#7147](https://github.com/macro-inc/macro/pull/7147), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking outside an open calendar event was also a FullCalendar date selection. The details closed and the new-event composer opened on the same press.

That press now only closes the details, matching Google Calendar. A later press on empty grid time still creates an event, and clicking another event still switches the open details.

The same commit is on `whutchinson98/fix-open-calendar-click-to-close`.

## How it was found

_not recorded_

## Prevention

- [x] `bun run test src/features/calendar/utils/open-event-outside-press.test.ts` (6 tests)
- [x] `just check`
- [x] `bun run check` (tsc)
- [ ] Desktop calendar: open an event, click empty grid time, confirm the details close and the composer does not open; click empty time again and confirm the composer opens; click a different event and confirm the details switch

The local stack has no connected Google calendar, so the week grid is covered by the connect-calendar empty state and this interaction could not be exercised in the browser.


<div><a href="https://cursor.com/agents/bc-9b9abc39-a38d-4251-95ad-8931bfee7789?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-9b9abc39-a38d-4251-95ad-8931bfee7789&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
