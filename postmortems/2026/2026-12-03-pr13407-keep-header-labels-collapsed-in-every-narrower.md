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
source: enriched
---

# fix(calendar): keep header labels collapsed in every narrower pane

[#13407](https://github.com/macro-inc/macro/pull/13407), merged 2026-12-03.

## Symptom

Calendar header labels could return as the pane got narrower after they had already collapsed.

## Root cause

The header used measured collapse for its labels but independently reduced control gaps at 440 px. The gap reduction made previously hidden labels fit again.

## Fix

`Header.tsx` makes tighter gaps one of the measured collapse steps. `CalendarMainSkeleton.tsx` applies the same sequence while loading.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/browser-test/header/header.browser.e2e.ts` checks that labels stay collapsed as width decreases.

## Prior art

- [#13091](https://github.com/macro-inc/macro/pull/13091): previously aligned the live header and loading skeleton.
