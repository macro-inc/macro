---
pr: 13407
title: "fix(calendar): keep header labels collapsed in every narrower pane"
date: 2026-12-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/browser-test/header/header.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-search.tsx"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calendar-view/views/CalendarMainSkeleton.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep header labels collapsed in every narrower pane

[#13407](https://github.com/macro-inc/macro/pull/13407), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The desktop Calendar header collapses its labels by measuring its own controls, but its gaps shrank from 8px to 4px at a fixed width: a container query that applied below a 440px pane. That rule ran outside the collapse, so a label the collapse had dropped just above 440px came back just below it:

- With the sidebar closed and Search on, Today showed the date number at 440–450px (Week) and 440–455px (Month), and its label again at 439px.
- The Day view showed "Sep" at 440–456px and "Sep 2026" again at 432–439px (sidebar open with Search on, or sidebar closed with Search off).

It switched once at the boundary, not in a loop. The header looked like it had more room in a narrower pane than in a wider one.

## Fix

The tighter gaps are now a step of the same collapse, taken after the title shortens ("September 2026" to "Sep 2026") and before it drops its year:

```
Search → view tabs → New → short title → 4px gaps → no year → Today's date
```

Each step's layout no longer depends on the pane's width, so the collapse drops each label at one width and keeps it dropped in every narrower pane. The loading skeleton takes the same steps in the same order.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/browser-test/header/header.browser.e2e.ts`
- `apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-search.tsx`

## Prior art

_not recorded_
