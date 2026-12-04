---
pr: 217
title: "fix(soup): fix fully broken project view"
date: 2025-11-18
area: "soup"
crates: []
paths:
  - "js/app/packages/block-project/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix(soup): fix fully broken project view

[#217](https://github.com/macro-inc/macro/pull/217), merged 2025-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

 `Block` in `js/app/packages/block-project/component/Block.tsx` initializes the project view configuration with `selectedEntities: []`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
