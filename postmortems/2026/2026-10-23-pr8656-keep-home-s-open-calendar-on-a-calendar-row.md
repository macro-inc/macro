---
pr: 8656
title: "fix(calendar): keep Home's open calendar on a calendar row"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/home-calendar-preview.test.ts"
  - "apps/web/src/features/home/home-calendar-preview.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep Home's open calendar on a calendar row

[#8656](https://github.com/macro-inc/macro/pull/8656), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Since #8640, a calendar row in Home (a reminder, a join request, any event) goes to a Calendar split that is already open. That check ran before anything else, so when Home's own calendar was open beside the list and a Calendar split was open too, the row went to the split and Home's calendar kept showing the previous event.

## Fix

The rule now matches how Home treats documents. Home's inline preview registers what it shows, and a row for a document Home already shows re-aims it in place. Only a document Home is not showing goes to the split that already has it. For calendar rows:

```
Home's calendar open?          yes -> re-aim Home's calendar (Calendar split untouched)
no, Calendar split open?       yes -> retarget that split (#8640: click/Enter focus it,
                                      arrow keys leave focus in the list)
neither                            -> open Home's calendar inline
```

Shift-click is unchanged. It keeps reusing the Calendar split, or opens one, like the notifications panel. The Calendar view is a shell that may be open more than once; only entities are never duplicated.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/home-calendar-preview.test.ts`

## Prior art

_not recorded_
