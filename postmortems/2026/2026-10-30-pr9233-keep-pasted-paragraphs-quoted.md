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
source: enriched
---

# fix(editor): keep pasted paragraphs quoted

[#9233](https://github.com/macro-inc/macro/pull/9233), merged 2026-10-30.

## Symptom

Pasting multiple paragraphs into a quote kept only the first paragraph quoted.

## Root cause

The Markdown paste path inserted generated nodes without preserving the quote context across paragraphs.

## Fix

The editor routes generated paste nodes through a shared insertion command that retains quote formatting for quoted selections. It handles plain text, HTML, and Lexical clipboard content.

## How it was found

_not recorded_

## Prevention

`LexicalMarkdown/component/core/browser-test/quotes.browser.e2e.ts` covers multi-paragraph paste, selection boundaries, and desktop and mobile layouts.

## Prior art

None found.
