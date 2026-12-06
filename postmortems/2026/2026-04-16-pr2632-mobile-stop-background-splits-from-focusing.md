---
pr: 2632
title: "fix[mobile]: stop background splits from focusing"
date: 2026-04-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: stop background splits from focusing

[#2632](https://github.com/macro-inc/macro/pull/2632), merged 2026-04-16.

## Symptom

Opening a background split on mobile could take keyboard focus.

## Root cause

The `SplitEvent.Insert` handler in `createSplitFocusTracker` focused the inserted split even when the event explicitly disabled activation.

## Fix

`SplitLayout.tsx` skips the insertion focus path when `event.activate` is false. Background insertion can leave focus with the current split.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#26](https://github.com/macro-inc/macro/pull/26): changed the split focus tracker and focus restoration.
