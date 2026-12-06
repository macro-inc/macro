---
pr: 2914
title: "fix: simple dropdown menu breaking app"
date: 2026-04-27
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/SimpleDropdown.tsx"
severity: user-facing
source: enriched
---

# fix: simple dropdown menu breaking app

[#2914](https://github.com/macro-inc/macro/pull/2914), merged 2026-04-27.

## Symptom

_not recorded_

## Root cause

The `SimpleDropdown.tsx` adapter destructured Solid props in its parameter list, losing reactive prop access.

## Fix

The adapter uses `splitProps` to discard `boundary`. It forwards the remaining reactive props to `DropdownMenu`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
