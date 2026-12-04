---
pr: 4474
title: "fix: collapse Similar Tasks pills to icons so task names stay readable"
date: 2026-07-03
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/TaskDuplicateList.tsx"
severity: user-facing
source: enriched
---

# fix: collapse Similar Tasks pills to icons so task names stay readable

[#4474](https://github.com/macro-inc/macro/pull/4474), merged 2026-07-03.

## Symptom

Names in the task composer's Similar Tasks section could truncate to a few characters because the property pills stayed full-width.

## Root cause

`TaskDuplicateList.tsx` lacked the named `u-list` container required by the task row's compact layout queries.

## Fix

The Similar Tasks list declares the `u-list` container. The existing row queries can collapse property pills to icons or avatars when space is constrained.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3745](https://github.com/macro-inc/macro/pull/3745): Earlier fixes to the duplicate-task frontend.
