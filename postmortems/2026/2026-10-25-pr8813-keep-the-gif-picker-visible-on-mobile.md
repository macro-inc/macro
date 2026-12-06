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
source: enriched
---

# fix(channels): keep the /gif picker visible on mobile

[#8813](https://github.com/macro-inc/macro/pull/8813), merged 2026-10-25.

## Symptom

On iOS, tapping GIF in the slash menu could leave the picker hidden or make it disappear when search took focus.

## Root cause

The tap blurred the editor, and the GIF menu depended on the live Lexical selection for opening and positioning.

## Fix

Preserve editor focus on pointer-down in `ActionsMenu.tsx` and let the picker open without a live selection. Snapshot the positioning range, size the grid to available height, and skip touch autofocus.

## How it was found

A user reported the iOS slash command failure.

## Prevention

Add a no-selection case in `FloatingGifMenu.test.tsx` and composer search-focus coverage in `composer-menu.browser.e2e.ts`.

## Prior art

None found.
