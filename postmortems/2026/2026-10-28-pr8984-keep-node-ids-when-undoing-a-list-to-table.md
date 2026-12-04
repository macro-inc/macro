---
pr: 8984
title: "fix(markdown): keep node ids when undoing a list-to-table conversion"
date: 2026-10-28
area: "markdown"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/reconcile.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/listToTableUndo.test.ts"
  - "packages/lexical-core/plugins/nodeIdPlugin.ts"
  - "packages/lexical-core/tests/node-id-plugin.test.ts"
severity: user-facing
source: backfilled
---

# fix(markdown): keep node ids when undoing a list-to-table conversion

[#8984](https://github.com/macro-inc/macro/pull/8984), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Converting a nested list to a table could not be undone cleanly in a
collaborative document. MACRO-019fae73-266d-7e3e-8eda-9b7bc6e1703c

The conversion itself was already a single, untagged Lexical update, and the
Loro undo manager records it as one step: undo puts the original list back in
the Loro document. The damage happens on the way back into the editor:

```
convert:  list ─┬─ item "column 1" ─ text#A            table ─ cell ─ paragraph ─ text#A
                └─ item ─ list ─ item ─ text#B   ──▶          cell ─ paragraph ─ text#B
                                                       (text#A, text#B move; the list and items are destroyed)

undo:     Loro restores the list with items and text#A, text#B
          reconciler: the list is new to Lexical, so it parsed the whole subtree from JSON
                      → a second text#A / text#B while the originals still sit in the table
                      → the id plugin sees the ids taken and renames the new nodes
          plus: the id map still held most of the destroyed list/items, so they were renamed too
```

After undo, 19 of 22 nodes in a test document had ids the shared document
did not know. The editor showed the list, but it no longer matched Loro: the
next sync rewrote the list under new ids, and remote edits addressed to the
original ids found nothing to apply to. A peer receiving the conversion went
through the same path in the other direction.

## Fix

`$reconcileLexicalState` now handles a node moving into a parent that is new to
the editor: when it creates a node from the shared state, children that already
exist elsewhere in the editor (same id and type) are moved in, not parsed again,
so they keep their ids and keys. The removal pass finds nodes by id instead of
by their old index, because a node may already have moved to its new parent by
the time its old parent is visited.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/listToTableUndo.test.ts`
- `packages/lexical-core/tests/node-id-plugin.test.ts`

## Prior art

_not recorded_
