---
pr: 9564
title: "fix(collab): stop a sync reset from erasing collaborators' edits"
date: 2026-11-05
area: "collab"
crates:
  - "collaboration"
paths:
  - "packages/collaboration/src/collab/engine.ts"
  - "packages/collaboration/src/collab/manager.ts"
  - "packages/collaboration/src/collab/testing.ts"
  - "packages/collaboration/src/collab/wal.ts"
severity: user-facing
source: enriched
---

# fix(collab): stop a sync reset from erasing collaborators' edits

[#9564](https://github.com/macro-inc/macro/pull/9564), merged 2026-11-05.

## Symptom

A collaboration reset could cause the next keystroke to overwrite other people's edits.

## Root cause

`SyncEngine` re-seeded the document as initialization. Already initialized editors did not rerun initialization, and the state update handler ignored that snapshot.

## Fix

Deliver unsent edits before replacing the document and keep unacknowledged updates in the write-ahead log. Apply the replaced state back to the editor so the next edit starts from the recovered content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
