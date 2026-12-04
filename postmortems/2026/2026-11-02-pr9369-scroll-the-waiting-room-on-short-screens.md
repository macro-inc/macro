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
source: enriched
---

# fix(calls): scroll the waiting room on short screens

[#9369](https://github.com/macro-inc/macro/pull/9369), merged 2026-11-02.

## Symptom

On a short phone viewport, the waiting room could cut off the Join button with no way to scroll to it.

## Root cause

The setup grid in `meeting-page.tsx` could exceed the available height without a scroll container.

## Fix

The meeting page wraps the grid in a shrinking vertical flex scroller. Setup remains centered when it fits, and the Join button is reachable by scrolling when it does not.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
