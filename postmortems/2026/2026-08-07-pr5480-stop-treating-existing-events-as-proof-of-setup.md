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
source: backfilled
---

# fix(calendar): stop treating existing events as proof of setup

[#5480](https://github.com/macro-inc/macro/pull/5480), merged 2026-08-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`CalendarDataStatus` short-circuited its setup check whenever any occurrence was on screen, so a requester with no working calendar connection of their own saw a plausible-looking partial calendar and no prompt — on mobile, where `enable-calendar-prompt-mobile` is off, the overlay is the only prompt surface, so nothing surfaced at all. Events are not evidence of setup: a grant revoked after a sync leaves its events behind, and delegated inboxes surface events the requester never connected.

Setup state now derives from the links alone, and presentation decides — the blocking overlay still covers an empty calendar, while a populated one gets the non-blocking pill already used for sync status. Verified against a local stack across all three states: no links/no events (overlay), link without the calendar scope + events (pill, events visible), and link with the scope granted (no pill).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
