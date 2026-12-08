---
pr: 10348
title: "fix(markdown): link URLs with underscores sent before they autolink"
date: 2026-11-11
area: "markdown"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/linksPlugin.test.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/documents.md"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/README.md"
  - "packages/lexical-core/tests/auto-link.test.ts"
  - "packages/lexical-core/transformers/auto-link.ts"
severity: user-facing
source: enriched
---

# fix(markdown): link URLs with underscores sent before they autolink

[#10348](https://github.com/macro-inc/macro/pull/10348), merged 2026-11-11.

## Symptom

Sending a bare URL immediately could render it as plain text if it contained characters such as underscores.

## Root cause

Live linking waited for the caret to leave, then Markdown export escaped punctuation in the still-plain URL. Import interpreted the escapes as an instruction to leave it literal.

## Fix

`packages/lexical-core/transformers/auto-link.ts` preserves complete URL text through Markdown export and import while retaining intentional unlink behavior. A newly typed URL can still link after it is sent.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/auto-link.test.ts` and `linksPlugin.test.ts` cover the Markdown round trip and a URL saved with the caret still at its end.

## Prior art

- [#8914](https://github.com/macro-inc/macro/pull/8914): Deferred live linking while the caret is inside a match.
- [#8601](https://github.com/macro-inc/macro/pull/8601): Added bare URL recognition on import.
