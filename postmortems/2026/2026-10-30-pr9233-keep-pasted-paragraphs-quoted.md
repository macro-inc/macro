---
pr: 9233
title: "fix(editor): keep pasted paragraphs quoted"
date: 2026-10-30
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/quote-paste.png"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quotes.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quotes.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/markdown-paste/markdownPastePlugin.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(editor): keep pasted paragraphs quoted

[#9233](https://github.com/macro-inc/macro/pull/9233), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Pasting text with paragraph breaks into a `> ` quote kept only the first paragraph quoted.

## Fix

- Preserve quote formatting on pasted paragraphs from plain-text, HTML, and Lexical clipboards while retaining inline formatting and surrounding text.
- Cover empty quotes, replacement across adjacent quotes, ranges containing unquoted text, continued typing, and saved messages on desktop, tablet, and phone.
- Update the editor guides and include browser proof below.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/quote-paste.png`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quotes.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quotes.tsx`

## Prior art

_not recorded_
