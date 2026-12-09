---
pr: 9072
title: "fix(editor): format the first paragraph in backward selections"
date: 2026-10-28
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/quotes-desktop.png"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/quotes-mobile.png"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quotes.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quotes.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quotes.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/node-transform/nodeTransformPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/node-transform/nodeTransformPlugin.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(editor): format the first paragraph in backward selections

[#9072](https://github.com/macro-inc/macro/pull/9072), merged 2026-10-28.

## Symptom

Applying a heading or Quote to a backward selection could leave the first selected paragraph unchanged.

## Root cause

Lexical's `$setBlocksType` treated the focus as the end for the block-start exclusion check, even on a backward range.

## Fix

Clone and normalize the selection to a forward range in `nodeTransformPlugin.ts` before formatting. Preserve the editor's real selection and leave a following paragraph unchanged when the range ends at its start.

## How it was found

_not recorded_

## Prevention

Add direction and boundary tests in `nodeTransformPlugin.test.ts` and browser coverage in `LexicalMarkdown/component/core/browser-test/quotes.browser.e2e.ts`.

## Prior art

None found.
