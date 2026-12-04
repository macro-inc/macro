---
pr: 8813
title: "fix(channels): keep the /gif picker visible on mobile"
date: 2026-10-25
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/ActionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingGifMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingGifMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/floatWithSelection.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/gif/gifPlugin.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): keep the /gif picker visible on mobile

[#8813](https://github.com/macro-inc/macro/pull/8813), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Slash rows now cancel `pointerdown` as well as `mousedown`, matching mentions, so the editor keeps its caret on iOS. The GIF command no longer requires a live Lexical selection. The picker snapshots the caret range (so `hide()` cannot follow the search field), sizes itself with `fullHeight` above a bottom composer, and skips search autofocus on touch.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingGifMenu.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.tsx`

## Prior art

_not recorded_
