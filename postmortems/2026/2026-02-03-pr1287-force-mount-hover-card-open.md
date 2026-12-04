---
pr: 1287
title: "fix: force mount hover card open"
date: 2026-02-03
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/HoverCard.tsx"
severity: user-facing
source: backfilled
---

# fix: force mount hover card open

[#1287](https://github.com/macro-inc/macro/pull/1287), merged 2026-02-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

parent cards now stay truly open (not just visually mounted) as long as any child is open eliminating the race condition with close delay

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
