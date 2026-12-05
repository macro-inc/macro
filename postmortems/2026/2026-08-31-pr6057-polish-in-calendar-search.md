---
pr: 6057
title: "fix(calendar): polish in-calendar search"
date: 2026-08-31
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/CalendarSearch.tsx"
  - "apps/web/src/lib/core/hotkey/tokens.ts"
  - "apps/web/src/lib/queries/calendar/mention-preview.ts"
severity: user-facing
source: enriched
---

# fix(calendar): polish in-calendar search

[#6057](https://github.com/macro-inc/macro/pull/6057), merged 2026-08-31.

## Symptom

The in-calendar search popover could not be opened with Command+F.

## Root cause

`CalendarSearch` had no registered find shortcut.

## Fix

`apps/web/src/features/block-calendar/components/CalendarSearch.tsx` registers Command+F
using the new calendar search token. It simplifies the initial input and adds a
read-only result card for occurrences that cannot be navigated to, backed by
`apps/web/src/lib/queries/calendar/mention-preview.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
