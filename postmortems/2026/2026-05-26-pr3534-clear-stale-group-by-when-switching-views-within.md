---
pr: 3534
title: "fix(soup): clear stale group-by when switching views within a split"
date: 2026-05-26
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): clear stale group-by when switching views within a split

[#3534](https://github.com/macro-inc/macro/pull/3534), merged 2026-05-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A split's soup state is shared across every view rendered in it, so when a split went inbox → tasks → inbox the returning inbox view kept the tasks view's `activeGroupId` because the duplicate-view check disabled persistence and the else branch only reset grouping when `initialGroupBy` was truthy. Reset grouping unconditionally in that branch.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
