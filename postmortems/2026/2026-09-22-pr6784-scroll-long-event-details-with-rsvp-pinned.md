---
pr: 6784
title: "fix(calendar): scroll long event details with RSVP pinned"
date: 2026-09-22
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/SelectedEventDetails.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): scroll long event details with RSVP pinned

[#6784](https://github.com/macro-inc/macro/pull/6784), merged 2026-09-22.

## Symptom

A long calendar event description could push the RSVP controls off screen.

## Root cause

`EventDetailsPopover` let its card grow with the description without capping its height.

## Fix

`SelectedEventDetails.tsx` limits the popover to the available viewport height or 32rem. The detail body scrolls inside that cap and the RSVP row stays pinned.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
