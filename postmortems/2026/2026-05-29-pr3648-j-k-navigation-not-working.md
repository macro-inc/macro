---
pr: 3648
title: "fix(projects): j/k navigation not working"
date: 2026-05-29
area: "projects"
crates: []
paths:
  - "js/app/packages/block-project/component/Block.tsx"
severity: user-facing
source: backfilled
---

# fix(projects): j/k navigation not working

[#3648](https://github.com/macro-inc/macro/pull/3648), merged 2026-05-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The custom scope creation/attachment was breaking because the block already setup a hotkey scope for that element. So, we just switch to use the scope exposed by the block system instead of creating a custom one. 

Note: this does not solve the issue of j/k navigation not working when the split element is focused. That requires a different solution that accounts for the project block being shown in preview panel.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
