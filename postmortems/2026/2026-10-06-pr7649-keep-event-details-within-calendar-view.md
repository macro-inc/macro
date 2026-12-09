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
source: enriched
---

# fix(calendar): keep event details within calendar view

[#7649](https://github.com/macro-inc/macro/pull/7649), merged 2026-10-06.

## Symptom

Calendar event details could overlap the app sidebar and get clipped, especially beside a full-width Day event.

## Root cause

The detail popover was positioned outside the calendar's own portal and collision boundary.

## Fix

`SelectedEventDetails.tsx` accepts the calendar viewport as a boundary and uses it for the popover. The card can overlap a wide event to fit within the pane while keeping RSVP controls visible.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6784](https://github.com/macro-inc/macro/pull/6784): Capped the height of the same details popover and pinned its RSVP controls.
