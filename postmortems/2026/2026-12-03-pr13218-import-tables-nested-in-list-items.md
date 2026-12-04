---
pr: 13218
title: "fix(lexical-core): import tables nested in list items"
date: 2026-12-03
area: "lexical-core"
crates:
  - "lexical-core"
paths:
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/tests/list-nested-tables.test.ts"
  - "packages/lexical-core/transformers/tables.ts"
severity: user-facing
source: backfilled
---

# fix(lexical-core): import tables nested in list items

[#13218](https://github.com/macro-inc/macro/pull/13218), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A GFM pipe table indented under a list item (as agents and other tools commonly write it) imported as literal pipe text appended to the list item, both through `documents.create({markdown})` (lexical-service `/markdown-snapshot` → `markdownToSerializedEditorStateWithIds`, `ALL_TRANSFORMERS`) and through `Document.setContent` (ai-editing-worker `prepareMarkdownBody` → `isolatePipeTables` + `E_TABLE_NODE`). Lexical runs element transformers only on top-level lines and has no tables inside list items, so indented rows never reached the table importer. Top-level tables already imported fine.

## Fix

The table is hoisted to the top level right after its item:

```
- item intro:            - item intro:        (list)
                         | A | B |            (table)
  | A | B |       →      |---|---|
  |---|---|              | 1 | 2 |
  | 1 | 2 |              - next item          (new list)
- next item
```

The table ends the list; the following items start a new list, and an ordered list keeps its numbering through the new list's `start` (e.g. `3.`).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/lexical-core/tests/list-nested-tables.test.ts`

## Prior art

_not recorded_
