---
pr: 4474
title: "fix: collapse Similar Tasks pills to icons so task names stay readable"
date: 2026-07-03
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/TaskDuplicateList.tsx"
severity: user-facing
source: backfilled
---

# fix: collapse Similar Tasks pills to icons so task names stay readable

[#4474](https://github.com/macro-inc/macro/pull/4474), merged 2026-07-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In the task composer's Similar Tasks section, the status/priority/assignee pills rendered at full width, truncating task names down to a few characters. Task names are the most important part of a duplicate candidate, so the pills now collapse to icon-only in constrained widths.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
