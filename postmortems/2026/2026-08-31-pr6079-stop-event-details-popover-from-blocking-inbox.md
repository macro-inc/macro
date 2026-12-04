---
pr: 6079
title: "fix(calendar): stop event details popover from blocking inbox arrow-key navigation"
date: 2026-08-31
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/SelectedEventDetails.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): stop event details popover from blocking inbox arrow-key navigation

[#6079](https://github.com/macro-inc/macro/pull/6079), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Arrow-key navigation in the inbox previews a calendar notification into the viewer split, where the event details popover auto-focused its first button on mount; hotkey scope follows focus, so the list's arrow-key hotkeys went silent and navigation got stuck. Prevent the popover's open auto-focus (matching the composer popovers) — it is already built to live without focus, and Escape still closes it via the document listener.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
