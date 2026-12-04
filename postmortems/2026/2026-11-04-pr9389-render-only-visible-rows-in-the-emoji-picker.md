---
pr: 9389
title: "fix(emoji): render only visible rows in the emoji picker"
date: 2026-11-04
area: "emoji"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Message/tests/action-menu.test.tsx"
  - "apps/web/src/lib/core/component/Emoji/EmojiSelector.tsx"
  - "apps/web/src/lib/core/component/Emoji/browser-test/emoji-picker.browser.e2e.ts"
  - "apps/web/src/lib/core/component/Emoji/browser-test/emoji-picker.html"
  - "apps/web/src/lib/core/component/Emoji/browser-test/emoji-picker.tsx"
  - "apps/web/src/lib/core/component/Emoji/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/Emoji/emoji-rows.test.ts"
  - "apps/web/src/lib/core/component/Emoji/emoji-rows.ts"
severity: user-facing
source: enriched
---

# fix(emoji): render only visible rows in the emoji picker

[#9389](https://github.com/macro-inc/macro/pull/9389), merged 2026-11-04.

## Symptom

The emoji reaction picker could open in Firefox with a heading and an otherwise empty panel.

## Root cause

`EmojiSelector` mounted the entire roughly 1,900-emoji catalog as buttons and size containers at once.

## Fix

`emoji-rows.ts` computes virtual header and emoji rows, and `EmojiSelector.tsx` mounts rows through `VList`. Keyboard selection scrolls its row into view.

## How it was found

The Firefox failure was reproduced with the production catalog loading successfully.

## Prevention

`apps/web/src/lib/core/component/Emoji/emoji-rows.test.ts` covers row layout. The adjacent `browser-test/emoji-picker.browser.e2e.ts` covers opening, scrolling, search, and keyboard selection.

## Prior art

None found.
