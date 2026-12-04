---
pr: 8619
title: "fix(channels): keep blank lines in composer drafts"
date: 2026-10-27
area: "channels"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/draft.browser.e2e.ts"
  - "apps/web/src/features/channel/Input/browser-test/draft.html"
  - "apps/web/src/features/channel/Input/browser-test/draft.tsx"
  - "apps/web/src/features/channel/Input/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.ts"
  - "packages/lexical-core/tests/preserve-lines.test.ts"
  - "packages/lexical-core/transformers/index.ts"
  - "packages/lexical-core/transformers/transformers.ts"
severity: user-facing
source: enriched
---

# fix(channels): keep blank lines in composer drafts

[#8619](https://github.com/macro-inc/macro/pull/8619), merged 2026-10-27.

## Symptom

Blank lines disappeared when revisiting a saved multiline channel draft.

## Root cause

The Markdown importer trimmed the single-space empty-paragraph marker before `PRESERVE_LINES` could match it.

## Fix

Use `protectEmptyParagraphLines` before Markdown import in `LexicalMarkdown/utils.ts`. Preserve the marker through normalization so the transformer can restore empty paragraphs.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/preserve-lines.test.ts` and `LexicalMarkdown/utils.test.ts` cover Markdown round trips. The channel input browser fixture checks draft remounting.

## Prior art

None found.
