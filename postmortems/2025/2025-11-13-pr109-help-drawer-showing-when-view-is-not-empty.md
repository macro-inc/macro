---
pr: 109
title: "fix: Help Drawer showing when View is not Empty"
date: 2025-11-13
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListEmptyState.tsx"
severity: user-facing
source: backfilled
---

# fix: Help Drawer showing when View is not Empty

[#109](https://github.com/macro-inc/macro/pull/109), merged 2025-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Help Drawers show on certain Soup tabs when you have nothing in that Soup tab. The setters that set this Help Drawer state needed to be wrapped in onMount() or else they fire too early.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
