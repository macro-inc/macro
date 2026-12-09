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
source: enriched
---

# fix(markdown): keep node ids when undoing a list-to-table conversion

[#8984](https://github.com/macro-inc/macro/pull/8984), merged 2026-10-28.

## Symptom

Undoing a nested list-to-table conversion could restore the shared list but fail to render it correctly in the editor.

## Root cause

The collaborative reconcile path handled node moves and serialized list indentation in ways that changed restored node identity or nesting.

## Fix

Preserve node identity while reconciling the restored tree. In `reconcile.ts`, ignore serialized list-item indent when comparing tree nodes because nesting already represents the indent.

## How it was found

_not recorded_

## Prevention

Added undo and ID coverage in `listToTableUndo.test.ts` and `packages/lexical-core/tests/node-id-plugin.test.ts`.

## Prior art

None found.
