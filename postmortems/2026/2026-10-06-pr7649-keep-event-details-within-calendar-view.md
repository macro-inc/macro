---
pr: 7649
title: "fix(calendar): keep event details within calendar view"
date: 2026-10-06
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep event details within calendar view

[#7649](https://github.com/macro-inc/macro/pull/7649), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Calendar event details could open over the app sidebar and get clipped, especially beside full-width events in Day view. Mount and constrain the popover within the calendar viewport, allow it to overlap wide events, and size the card to the available pane space while keeping RSVP controls visible.

Validated in the browser in Day, Week, and Month views, including edge events, resizing down to a 288px-wide calendar pane, and focus restoration after closing. All 393 calendar-related tests, TypeScript checking, and `just check` passed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
