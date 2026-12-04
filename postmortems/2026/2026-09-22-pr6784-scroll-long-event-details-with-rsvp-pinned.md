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
source: backfilled
---

# fix(calendar): scroll long event details with RSVP pinned

[#6784](https://github.com/macro-inc/macro/pull/6784), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A long description was growing the details popover off the screen. Cap the card and scroll the body so the RSVP row stays reachable.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
