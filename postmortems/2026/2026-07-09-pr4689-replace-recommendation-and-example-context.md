---
pr: 4689
title: "fix(home): replace recommendation and example context"
date: 2026-07-09
area: "home"
crates: []
paths:
  - "js/app/packages/app/component/home/home-composer-selection.test.ts"
  - "js/app/packages/app/component/home/home-composer-selection.ts"
  - "js/app/packages/app/component/home/home-examples.tsx"
  - "js/app/packages/app/component/home/home-hub.tsx"
  - "js/app/packages/app/component/home/home.tsx"
severity: user-facing
source: backfilled
---

# fix(home): replace recommendation and example context

[#4689](https://github.com/macro-inc/macro/pull/4689), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Replaces the Home composer draft and attachments when selecting a recommendation or example so repeated selections do not accumulate stale context.

Macro task: cBSi1fbaHQQgt5nYkWrVZ

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/app/component/home/home-composer-selection.test.ts`

## Prior art

_not recorded_
