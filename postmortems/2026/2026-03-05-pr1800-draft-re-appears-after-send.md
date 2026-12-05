---
pr: 1800
title: "fix(email): Draft re-appears after send"
date: 2026-03-05
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): Draft re-appears after send

[#1800](https://github.com/macro-inc/macro/pull/1800), merged 2026-03-05.

## Symptom

A sent reply could return as a draft after reopening the thread. Undo could also fail to restore the editor after navigation or if send happened before the draft-save debounce.

## Root cause

In `block-email/component/BaseInput.tsx`, the module-level `undoReplySnapshot` doubled as the pending-send snapshot and a remount restore signal. The undo toast used a closure over the original instance, and sending did not wait for a saved draft.

## Fix

The input separates the snapshots for undo and remount, registers a restore callback on the live instance, and waits for `executeSaveDraft()` before sending. A regular remount no longer consumes the pending-send snapshot.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
