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
source: enriched
---

# fix(markdown): draw SVG code previews as images

[#11304](https://github.com/macro-inc/macro/pull/11304), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The SVG preview mounted the code block's SVG markup inline.

## Fix

`CodeBoxAccessory.tsx` parses the first SVG in a detached document and renders it as an image. This isolates the authored SVG from the page.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/svg-preview.browser.e2e.ts` exercises the image preview.

## Prior art

None found.
