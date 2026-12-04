---
pr: 5480
title: "fix(calendar): stop treating existing events as proof of setup"
date: 2026-08-07
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/CalendarDataStatus.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): stop treating existing events as proof of setup

[#5480](https://github.com/macro-inc/macro/pull/5480), merged 2026-08-07.

## Symptom

A user without their own working calendar connection could see existing events without any setup prompt.

## Root cause

`CalendarDataStatus.tsx` skipped setup checks when occurrences were displayed, even if those events came from a revoked grant or delegated inbox.

## Fix

`CalendarDataStatus` derives setup from the connection links. It uses a blocking overlay for an empty calendar and a status pill when existing events remain visible.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
