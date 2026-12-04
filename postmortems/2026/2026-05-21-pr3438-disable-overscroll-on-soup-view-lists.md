---
pr: 3438
title: "fix: disable overscroll on soup-view lists"
date: 2026-05-21
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: backfilled
---

# fix: disable overscroll on soup-view lists

[#3438](https://github.com/macro-inc/macro/pull/3438), merged 2026-05-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Prevents the overscroll bounce on the virtualized soup list, so clicks register immediately instead of waiting for the bounce animation to finish.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
