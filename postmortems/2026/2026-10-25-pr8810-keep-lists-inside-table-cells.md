---
pr: 8810
title: "fix(md): keep lists inside table cells"
date: 2026-10-25
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableCellContent.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tablePlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableTestUtils.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(md): keep lists inside table cells

[#8810](https://github.com/macro-inc/macro/pull/8810), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

Creating a numbered or bulleted list in a markdown table cell deleted the list and its text. Reported in support: a user could not keep a list inside a table.

This is a regression from [\#7705](https://github.com/macro-inc/macro/pull/7705) (`TaskListNode`, Oct 7). The table-cell sanitizer from earlier table work ([\#8076](https://github.com/macro-inc/macro/pull/8076), [\#6468](https://github.com/macro-inc/macro/pull/6468), [\#5928](https://github.com/macro-inc/macro/pull/5928), [\#5951](https://github.com/macro-inc/macro/pull/5951)) only allowed type `list`. After `ListNode` is replaced at runtime by `TaskListNode` (`task-list`), the transform treated the list as a disallowed block and removed it.

MACRO-4114

## Fix

The cell transform keeps a fixed allowlist of block types (and wraps stray inlines in a paragraph). `custom-code` is already on that list because `CodeNode` is replaced the same way. `task-list` is the equivalent for lists.

```
cell child type
  list / task-list / paragraph / \u2026  \u2192 keep
  inline                             \u2192 wrap in paragraph
  anything else (nested table, \u2026)   \u2192 remove
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableCellContent.test.ts`

## Prior art

_not recorded_
