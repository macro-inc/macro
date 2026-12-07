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
source: enriched
---

# fix(md): keep lists inside table cells

[#8810](https://github.com/macro-inc/macro/pull/8810), merged 2026-10-25.

## Symptom

Creating a numbered or bulleted list inside a Markdown table cell removed the list and its text.

## Root cause

The sanitizer in `tablePlugin.ts` allowed `list`, but the editor's runtime replacement serialized the list as `task-list`.

## Fix

Allow `task-list` in table cells. Register the production node replacements in `tableTestUtils.ts` so the test editor exercises the same node types.

## How it was found

A user reported that lists could not be kept inside table cells.

## Prevention

`plugins/tables/tableCellContent.test.ts` verifies that list conversion keeps list type and text.

## Prior art

- [#7705](https://github.com/macro-inc/macro/pull/7705): Introduced the runtime list replacement.
- [#6468](https://github.com/macro-inc/macro/pull/6468): Changed table-cell content preservation in the sanitizer.
