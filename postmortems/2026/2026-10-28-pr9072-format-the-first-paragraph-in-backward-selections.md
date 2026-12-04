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
source: backfilled
---

# fix(editor): format the first paragraph in backward selections

[#9072](https://github.com/macro-inc/macro/pull/9072), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Applying Quote or a heading to a backward selection that reaches the start of the first paragraph leaves that paragraph unchanged. The block formatter treats the selection focus as the range end even when the selection runs backward.

## Fix

- Pass a forward copy of the range to block formatting, preserving the editor's actual selection direction and text.
- Keep a following paragraph unchanged when the range ends exactly at its start.
- Add regression coverage for both selection directions, boundary handling, and formatting through the desktop/tablet menu and phone ribbon.
- Document the editor behavior and include browser screenshots.

<details>
<summary>Browser screenshots</summary>

Desktop



Phone



</details>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/quotes-desktop.png`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/quotes-mobile.png`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quotes.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quotes.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quotes.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/node-transform/nodeTransformPlugin.test.ts`

## Prior art

_not recorded_
