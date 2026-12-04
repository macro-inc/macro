---
pr: 11304
title: "fix(markdown): draw SVG code previews as images"
date: 2026-11-18
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/accessory/CodeBoxAccessory.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/svg-preview.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/svg-preview.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/svg-preview.tsx"
severity: user-facing
source: backfilled
---

# fix(markdown): draw SVG code previews as images

[#11304](https://github.com/macro-inc/macro/pull/11304), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

SVG code block previews render as images instead of inline markup.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/svg-preview.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/svg-preview.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/svg-preview.tsx`

## Prior art

_not recorded_
