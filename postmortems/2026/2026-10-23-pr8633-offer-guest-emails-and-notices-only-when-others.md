---
pr: 8633
title: "fix(calendar): offer guest emails and notices only when others are invited"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/EventGuests.test.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): offer guest emails and notices only when others are invited

[#8633](https://github.com/macro-inc/macro/pull/8633), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A snapshot lists you as its only guest, so its details offered Copy guest emails (which copied only your own address), and deleting an event nobody else is on still promised "Guests will be notified." Copy guest emails now follows the existing Email guests rule and hides when you are the only guest, which a snapshot always is. The delete prompt mentions notifications only when someone besides you is on the event; snapshots keep their "Delete your copy" wording. Both decisions came from Gab's coordinating session, and the agent guide is updated to match.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/EventGuests.test.tsx`
- `apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx`

## Prior art

_not recorded_
