---
pr: 1697
title: "fix[task-composer]: better handling for task creation failure"
date: 2026-02-26
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/ui/components/Button.tsx"
severity: user-facing
source: enriched
---

# fix[task-composer]: better handling for task creation failure

[#1697](https://github.com/macro-inc/macro/pull/1697), merged 2026-02-26.

## Symptom

The task composer could accept repeat submissions during creation. Closing the composer before a result also needed a way to recover a failed draft.

## Root cause

The submit flow in `js/app/packages/block-md/component/ComposeTask.tsx` lacked an in-flight guard and coupled draft cleanup to waiting in the open composer.

## Fix

Track `isCreating` to reject repeat submissions. For single creation, snapshot the draft and close the composer before awaiting the result, then restore and reopen it if creation returns no document ID.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1594](https://github.com/macro-inc/macro/pull/1594): first preserved the composer draft on task creation failure.
