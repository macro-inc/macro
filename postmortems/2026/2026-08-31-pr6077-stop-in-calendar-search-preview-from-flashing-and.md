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
source: backfilled
---

# fix(calendar): stop in-calendar search preview from flashing and resetting grid scroll

[#6077](https://github.com/macro-inc/macro/pull/6077), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Two follow-ups to #6057: cancel the Enter keydown so its default activation can't click the preview's freshly focused Back button (which instantly closed the preview and re-selected the input text), and guard the mention-preview query with `isPending` so reading `data` while pending no longer suspends the split's Suspense boundary — that detached the calendar behind the popover and the browser dropped its scroll position, snapping the grid back to midnight on the first Enter.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
