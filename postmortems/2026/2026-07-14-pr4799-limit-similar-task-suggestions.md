---
pr: 4799
title: "fix(tasks): limit similar task suggestions"
date: 2026-07-14
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/TaskDuplicateList.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): limit similar task suggestions

[#4799](https://github.com/macro-inc/macro/pull/4799), merged 2026-07-14.

## Symptom

The task creation modal could display more than two similar tasks.

## Root cause

`SimilarTasksInner` passed the full similarity result list through.

## Fix

`TaskDuplicateList.tsx` takes the first two suggestions when input is present.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
