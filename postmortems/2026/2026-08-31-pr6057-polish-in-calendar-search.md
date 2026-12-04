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
source: backfilled
---

# fix(calendar): polish in-calendar search

[#6057](https://github.com/macro-inc/macro/pull/6057), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Polishes the in-calendar search popover: binds Cmd+F to open it (matching the channel find-bar), drops the input focus ring and the "type at least 3 characters" hint (the popover is just the input until you type), and changes the placeholder to "Search by event name".

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
