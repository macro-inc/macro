---
pr: 6915
title: "fix(calendar): select the reminded instance when opening a calendar notification"
date: 2026-09-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/inbox-view/inbox-preview-navigation.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): select the reminded instance when opening a calendar notification

[#6915](https://github.com/macro-inc/macro/pull/6915), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening a reminder for a recurring event from the Inbox wrote the row's own time (the series' first instance) into the preview URL instead of the reminder's instance time, so the calendar looked for the occurrence in the wrong day and selected nothing. The Inbox preview route now resolves the time the same way the calendar focus target does, preferring the reminder's instance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/utils.test.ts`

## Prior art

_not recorded_
