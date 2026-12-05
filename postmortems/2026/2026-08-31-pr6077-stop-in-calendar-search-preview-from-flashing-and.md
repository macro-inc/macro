---
pr: 6077
title: "fix(calendar): stop in-calendar search preview from flashing and resetting grid scroll"
date: 2026-08-31
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/CalendarSearch.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): stop in-calendar search preview from flashing and resetting grid scroll

[#6077](https://github.com/macro-inc/macro/pull/6077), merged 2026-08-31.

## Symptom

Pressing Enter on an in-calendar search result could flash the preview closed and reset the grid scroll to midnight.

## Root cause

Enter's default activation could reach the newly focused Back button. Reading a pending preview query also suspended the split and detached the calendar grid.

## Fix

`CalendarSearchControl` in `CalendarSearch.tsx` prevents default Enter handling when opening a result. `CalendarEventPreviewContent` checks `isPending` before reading preview data.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6057](https://github.com/macro-inc/macro/pull/6057): Earlier in-calendar search changes that this patch follows up.
