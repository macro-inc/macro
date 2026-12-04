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
source: backfilled
---

# fix(editor): keep typed start numbers on ordered lists

[#9253](https://github.com/macro-inc/macro/pull/9253), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Typing a numbered-list marker other than `1`, then Enter, turned the line into a list that always started at 1.

MACRO-4459

## Fix

`$createListNode` is replaced with `TaskListNode` in every editor. The replacement now copies `start` instead of defaulting to 1. Enter on a bare `N.` uses the same converter, so the typed number is kept.

```
6. + Enter  →  <ol start="6">
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/lists.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/ordered-list-start.png`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/markdown-shortcuts/markdownShortcutsPlugin.test.ts`
- `packages/lexical-core/tests/list-transformers.test.ts`

## Prior art

_not recorded_
