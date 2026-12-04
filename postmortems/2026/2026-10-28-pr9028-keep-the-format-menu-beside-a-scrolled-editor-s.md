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
source: backfilled
---

# fix(composer): keep the format menu beside a scrolled editor's selection

[#9028](https://github.com/macro-inc/macro/pull/9028), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

When editing a long channel message, the composer is capped at 225px and scrolls. Selecting text that runs past the visible bottom put the floating format menu (Bold, Italic, Link, Body…) under the selection's hidden end, far below the composer and over unrelated messages.

## Fix

The menu anchored to the selection range's full bounding rectangle. It now anchors to that rectangle intersected with every overflow-clipping ancestor and the viewport, so it sits just below the visible part of the selection. If the selection is fully scrolled out of view, the real rectangle is kept so `hide()` still hides the menu.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.tsx`

## Prior art

_not recorded_
