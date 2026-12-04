---
pr: 9253
title: "fix(editor): keep typed start numbers on ordered lists"
date: 2026-11-02
area: "editor"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/lists.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/ordered-list-start.png"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/markdown-shortcuts/markdownShortcutsPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/pluginManager.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/documents.md"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/node-list.ts"
  - "packages/lexical-core/tests/list-transformers.test.ts"
  - "packages/lexical-core/transformers/customTransformers.ts"
  - "packages/lexical-core/transformers/index.ts"
severity: user-facing
source: enriched
---

# fix(editor): keep typed start numbers on ordered lists

[#9253](https://github.com/macro-inc/macro/pull/9253), merged 2026-11-02.

## Symptom

Typing a numbered-list marker other than 1 and pressing Enter could create a list starting at 1.

## Root cause

The `TaskListNode` replacement dropped `ListNode`'s start value, and the Enter transformers lacked the bare ordered-list marker conversion.

## Fix

Preserve the original start when wrapping the list node. Register `ORDERED_LIST_ENTER` and render nondefault start values in `StaticMarkdown.tsx`.

## How it was found

_not recorded_

## Prevention

Add typed and exported list coverage in `packages/lexical-core/tests/list-transformers.test.ts`, `markdownShortcutsPlugin.test.ts` and `StaticMarkdown.test.tsx`.

## Prior art

None found.
