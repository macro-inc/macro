---
pr: 8224
title: "fix(mentions): keep bin headers steady when View all disappears"
date: 2026-10-18
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/knip.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/item-bin.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/item-bin.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/item-bin.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/ItemBin.tsx"
severity: user-facing
source: enriched
---

# fix(mentions): keep bin headers steady when View all disappears

[#8224](https://github.com/macro-inc/macro/pull/8224), merged 2026-10-18.

## Symptom

Filtering away View all in a mentions category moved the header label and its first row.

## Root cause

`ItemBin.tsx` put a 24-pixel button in a row whose label needed only 16 pixels. The button set the row height while visible.

## Fix

The View all button uses `-my-1` so its hit area stays 24 pixels while its vertical footprint is 16 pixels. The header keeps the same height after filtering hides the button.

## How it was found

A browser measurement showed the label move by four pixels and the first row by eight pixels.

## Prevention

`MentionsMenu/browser-test/item-bin.browser.e2e.ts` compares header and first-row positions before and after filtering.

## Prior art

- [#8153](https://github.com/macro-inc/macro/pull/8153): Changed the View all button to a fixed 24-pixel height.
