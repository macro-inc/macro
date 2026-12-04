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
source: enriched
---

# fix(markdown): recognize bare URLs across message imports

[#8601](https://github.com/macro-inc/macro/pull/8601), merged 2026-10-26.

## Symptom

Bare URLs in static agent messages could render as plain text while explicit Markdown links worked.

## Root cause

URL detection lived in the composer, outside the shared static Markdown import path.

## Fix

Move URL recognition to `packages/lexical-core/utils/auto-link.ts` and apply it during inline import before formatting consumes URL punctuation. Preserve explicit unlink markers.

## How it was found

_not recorded_

## Prevention

Updated `packages/lexical-core/tests/auto-link.test.ts` and `LexicalMarkdown/plugins/links/linksPlugin.test.ts`.

## Prior art

None found.
