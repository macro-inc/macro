---
pr: 9369
title: "fix(calls): scroll the waiting room on short screens"
date: 2026-11-02
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/meetings/views/meeting-page.tsx"
severity: user-facing
source: backfilled
---

# fix(calls): scroll the waiting room on short screens

[#9369](https://github.com/macro-inc/macro/pull/9369), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

On phones the call waiting room is taller than the viewport, and the page could not scroll, so the Join button was cut off and could not be reached.

## Fix

Wrap the waiting-room setup grid in a flex scroller (`flex min-h-0 flex-1 overflow-y-auto`). It stays vertically centered when it fits and scrolls from the top when it does not; the header stays put and the in-call layout is unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
