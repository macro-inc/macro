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
source: enriched
---

# fix(web): close an open calendar event on outside click

[#7147](https://github.com/macro-inc/macro/pull/7147), merged 2026-09-29.

## Symptom

Clicking empty calendar space outside an open event closed its details and opened the new-event composer on the same press.

## Root cause

FullCalendar interpreted the popover's outside press as a date selection.

## Fix

Classify outside presses in `open-event-outside-press.ts`. In `Page.tsx`, consume and unselect the corresponding suppressed selection so a subsequent grid press can create an event.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/utils/open-event-outside-press.test.ts` covers the outside-press paths.

## Prior art

None found.
