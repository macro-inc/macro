---
pr: 3917
title: "fix(soup-view): save group-by as history entry state"
date: 2026-06-09
area: "soup-view"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: backfilled
---

# fix(soup-view): save group-by as history entry state

[#3917](https://github.com/macro-inc/macro/pull/3917), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Group-by now propagates through split history entry state (same mechanism as search state and collapsed groups), so back/forward restores each entry's grouping — including an explicit "none". Removes the localStorage group-by preference; fresh navigations use the view default.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
