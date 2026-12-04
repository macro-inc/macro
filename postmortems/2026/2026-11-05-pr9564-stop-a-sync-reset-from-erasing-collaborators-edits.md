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
source: backfilled
---

# fix(collab): stop a sync reset from erasing collaborators' edits

[#9564](https://github.com/macro-inc/macro/pull/9564), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

A sync reset could delete other people's text. When the sync engine resets, most often because a remote update can't be imported into a document seeded from a shallow snapshot, it re-seeds the Loro document from the server but never updates the editor:

- `manager.reset()` calls `setInitialized(true)` on a manager that is already initialized, so the editor's initialization doesn't run again;
- the reset's state is tagged as an initialization, which `SyncEngine.onStateUpdate` ignores.

The editor keeps showing the old content. The next keystroke syncs the editor's whole state into Loro (`mirror.setState`), which deletes everything the editor wasn't showing, including the remote edits that caused the reset, for every collaborator. On the reset path the replaced document also dropped this peer's own unsent edits; they could no longer be merged into the new one locally.

Browser logs show about 85 resets in two weeks across 35 people (28 on external accounts), 81 of them within a minute of the person opening the document. Reproduced in the real Markdown editor (`CollabProvider`, sync engine, Loro mirror) with the server's shallow-snapshot seeding:

1. Bob edits offline while Alice edits.
2. Carol reloads.
3. Bob reconnects and his edit makes Carol reset.
4. Carol types.

Before this change, Bob's text was erased from the server and from every editor, including Bob's. Carol's Loro document had it, but her editor didn't. After this change everyone keeps everyone's text.

## Fix

```
remote update can't import ─► reset: flush WAL ─► fetch server snapshot ─► re-seed Loro
                                                                             │
before: editor still shows the old document ─► next keystroke writes it back ✗
after:  engine hands the new state to its binding (same path as any remote update)
        before local edits can sync ─► editor shows the server's document     ✓
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
