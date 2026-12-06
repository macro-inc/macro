---
pr: 1594
title: "fix[tasks]: don't clear task composer if task creation fails"
date: 2026-02-19
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-md/component/ComposeTask.tsx"
severity: user-facing
source: enriched
---

# fix[tasks]: don't clear task composer if task creation fails

[#1594](https://github.com/macro-inc/macro/pull/1594), merged 2026-02-19.

## Symptom

If task creation failed, the composer cleared the draft and form, leaving the user to reenter the task.

## Root cause

In `js/app/packages/block-md/component/ComposeTask.tsx`, the submit handler started `createTaskWithProperties` and cleared the form without waiting for a successful result.

## Fix

Await `createTaskWithProperties` and check for a document ID before clearing the draft. A failed creation leaves the draft available for retry.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
