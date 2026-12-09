---
pr: 1579
title: "fix: remove mobile dock gradient"
date: 2026-02-19
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileDock.tsx"
severity: user-facing
source: enriched
---

# fix: remove mobile dock gradient

[#1579](https://github.com/macro-inc/macro/pull/1579), merged 2026-02-19.

## Symptom

The mobile dock had a gradient background.

## Root cause

`MobileDock.tsx` styled the dock with `bg-linear-to-t`, `from-page`, and `to-panel`.

## Fix

Replace the gradient classes with `bg-page`. The mobile dock now uses a solid page background.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
