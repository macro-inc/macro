---
pr: 4936
title: "fix(mobile): mobile search stacking context"
date: 2026-07-16
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/features/command/mobile/MobileSearch.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): mobile search stacking context

[#4936](https://github.com/macro-inc/macro/pull/4936), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

The standard mobile split panel lacked an isolated stacking context, and mobile search used priority 20.

## Fix

Add `mobile:isolate` to the ordinary split container in `SplitPanel.tsx`. Raise both mobile search priorities to 100 in `MobileSearch.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
