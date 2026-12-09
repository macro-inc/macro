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
source: enriched
---

# fix(calendar): stop event details popover from blocking inbox arrow-key navigation

[#6079](https://github.com/macro-inc/macro/pull/6079), merged 2026-08-31.

## Symptom

Arrow-key navigation in Inbox stopped after previewing a calendar notification.

## Root cause

`EventDetailsPopover` in `SelectedEventDetails.tsx` auto-focused its first button, moving focus out of the inbox hotkey scope.

## Fix

`EventDetailsPopover` prevents open autofocus, leaving focus on the inbox when a preview opens. Escape still reaches the existing document listener.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
