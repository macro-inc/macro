---
pr: 9028
title: "fix(composer): keep the format menu beside a scrolled editor's selection"
date: 2026-10-28
area: "composer"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingFormatMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/floatWithSelection.ts"
severity: user-facing
source: enriched
---

# fix(composer): keep the format menu beside a scrolled editor's selection

[#9028](https://github.com/macro-inc/macro/pull/9028), merged 2026-10-28.

## Symptom

Selecting text that extended beyond a scrolled channel editor placed the floating format menu below the visible composer.

## Root cause

The positioning code used the full selection range rectangle, including the part clipped by overflow ancestors.

## Fix

Add `clipToVisible` to `floatWithSelection.ts` and enable it in `FloatingFormatMenu.tsx`. Anchor to the visible intersection and keep existing hide behavior for a fully clipped selection.

## How it was found

_not recorded_

## Prevention

`composer-menu.browser.e2e.ts` covers clipped and unclipped anchors in a scrolling editor.

## Prior art

None found.
