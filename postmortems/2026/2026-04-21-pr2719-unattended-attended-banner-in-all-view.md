---
pr: 2719
title: "fix(call): unattended/attended banner in all view"
date: 2026-04-21
area: "call"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: enriched
---

# fix(call): unattended/attended banner in all view

[#2719](https://github.com/macro-inc/macro/pull/2719), merged 2026-04-21.

## Symptom

The attended or unattended banner was absent from All rows without an explicit Soup tab.

## Root cause

Both render branches in `js/app/packages/entity/src/composed/ListEntity.tsx` compared the optional active tab directly with `all`.

## Fix

`NarrowInboxLayout` and `WideLayout` default an absent tab to `all` before checking whether to show the banner. This covers both row layouts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
