---
pr: 5937
title: "fix(calendar): rsvp accepted event styling"
date: 2026-08-26
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/calendar.css"
severity: user-facing
source: enriched
---

# fix(calendar): rsvp accepted event styling

[#5937](https://github.com/macro-inc/macro/pull/5937), merged 2026-08-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In `calendar.css`, accepted RSVP events receive a panel background, calendar-colored border and gradient, and muted text. The selector excludes dot events and selected content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
