---
pr: 8601
title: "fix(markdown): recognize bare URLs across message imports"
date: 2026-10-26
area: "markdown"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/package.json"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/autolinks-desktop.png"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/autolinks-mobile.png"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/autoLink.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/linksPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/linksPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/version.ts"
  - "bun.lock"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/documents.md"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/CLAUDE.md"
  - "packages/lexical-core/README.md"
  - "packages/lexical-core/nodes/UnlinkedTextNode.ts"
  - "packages/lexical-core/package.json"
  - "packages/lexical-core/tests/auto-link.test.ts"
  - "packages/lexical-core/transformers/auto-link.ts"
  - "packages/lexical-core/transformers/index.ts"
  - "packages/lexical-core/transformers/transformers.ts"
  - "packages/lexical-core/utils/auto-link.ts"
severity: user-facing
source: backfilled
---

# fix(markdown): recognize bare URLs across message imports

[#8601](https://github.com/macro-inc/macro/pull/8601), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Agent messages containing a bare App Store URL render it as plain text, while an explicit `[label](url)` link works. URL recognition previously ran in the live composer but not in the shared Markdown importer used by static messages.

## Fix

Move the existing URL matcher into lexical-core and apply it during inline Markdown import. This gives messages and editors the same URL recognition and validation, before Markdown formatting can consume punctuation inside a URL. Existing messages benefit when rendered without rewriting their stored content.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/autolinks-desktop.png`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/autolinks-mobile.png`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/linksPlugin.test.ts`
- `packages/lexical-core/tests/auto-link.test.ts`

## Prior art

_not recorded_
