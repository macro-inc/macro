---
pr: 2631
title: "fix[mobile]: task bug"
date: 2026-04-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/app/component/split-layout/mobile/createMobileSwipeLayout.ts"
severity: user-facing
source: enriched
---

# fix[mobile]: task bug

[#2631](https://github.com/macro-inc/macro/pull/2631), merged 2026-04-16.

## Symptom

_not recorded_

## Root cause

In `split-layout/layoutManager.ts`, URL reconciliation compared all splits with URL state, including background mobile splits absent from the URL.

## Fix

Match URL entries only against visible splits and retain excluded splits in the result. In `createMobileSwipeLayout.ts`, confirm that the saved background ID still refers to a registered split.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#171](https://github.com/macro-inc/macro/pull/171): Earlier fix to split creation during URL reconciliation.
- [#478](https://github.com/macro-inc/macro/pull/478): Earlier fix to split registration timing during reconciliation.
