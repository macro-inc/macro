---
pr: 11330
title: "fix(markdown): stop an unchanged document from counting as an edit"
date: 2026-11-18
area: "markdown"
crates:
  - "collaboration"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/fixture.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/loroSyncState.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.ts"
  - "packages/collaboration/src/collab/engine.test.ts"
  - "packages/collaboration/src/collab/engine.ts"
severity: user-facing
source: backfilled
---

# fix(markdown): stop an unchanged document from counting as an edit

[#11330](https://github.com/macro-inc/macro/pull/11330), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Opening a document created through the API could move its Updated time, and log an `edited` activity, for whoever opened it. Every write of the editor's state adds two derived fields: `searchText` on each top-level block (builds with `ENABLE_MARKDOWN_SEARCH_TEXT`, today development builds such as dev.macro.com) and the markdown version stamp on the root (every build). A body created through the API stores neither, so a write of its unchanged state wrote them on their own, and the sync service counts any change to the stored state as an edit.

The trigger seen on dev was not reproduced on purpose. Two opens wrote `searchText` alone, and seven instrumented attempts to make that recur failed. What reproduces the write every time is a local update that dirties nodes without changing them. Registering a node transform on a loaded editor makes one, because Lexical marks every node of that type dirty; a plugin that mounts after the document loaded does exactly that. On dev's current bundle that update sent `searchText` for all three blocks of an API document plus the version stamp, and moved its Updated time. This change guards the one place every write passes through, so the symptom is prevented on every path whatever the trigger.

## Fix

A write is now built against the state stored in Loro. A derived field keeps its stored value, including none, unless the content it derives from changed:

- a block's `searchText` changes only when that block's content changed, or when a stored value no longer matches the block's text (concurrent edits to one block merge its text but keep one peer's `searchText`); a block that stores none keeps none;
- the root's `documentMetadata` changes only when something in the document changed (a block, the block order, or a root field). The stamp then goes out with the next real edit.

To keep a keystroke cheap, the update listener records the top-level blocks each update dirties, and a write compares only those blocks with their stored copies. Lexical marks every ancestor of a changed node dirty, so an edit anywhere in a block marks the block.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/loroSyncState.test.ts`
- `packages/collaboration/src/collab/engine.test.ts`

## Prior art

_not recorded_
