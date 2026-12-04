---
pr: 3770
title: "fix(task-dedup): improve duplicate judge prompt"
date: 2026-06-04
area: "task-dedup"
crates: []
paths:
  - "js/app/packages/block-md/component/TaskDuplicateList.tsx"
  - "rust/cloud-storage/task_dedup/src/outbound/judge.rs"
severity: user-facing
source: enriched
---

# fix(task-dedup): improve duplicate judge prompt

[#3770](https://github.com/macro-inc/macro/pull/3770), merged 2026-06-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`rust/cloud-storage/task_dedup/src/outbound/judge.rs` gives the duplicate judge a concrete equivalence rule based on whether completing one task would substantially complete the other. `TaskDuplicateList.tsx` increases the request debounce from 150 to 300 ms.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3735](https://github.com/macro-inc/macro/pull/3735): addressed task duplicate detection in the same flow.
