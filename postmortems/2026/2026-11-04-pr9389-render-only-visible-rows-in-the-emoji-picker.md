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
source: backfilled
---

# fix(emoji): render only visible rows in the emoji picker

[#9389](https://github.com/macro-inc/macro/pull/9389), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

The emoji reaction picker mounted every emoji at once: about 1,900 buttons, each a size container holding a color glyph. In Firefox it could open showing only the first group's heading and an empty panel. The catalog chunk itself loads and evaluates correctly in production, so the problem is rendering, not data.

## Fix

- `emoji-rows.ts` lays the picker's groups out as header and emoji rows (`columns` per row) and maps each emoji's flat index to its row.
- `EmojiSelector` renders those rows through a `virtua` `VList`, so only the rows in view mount (about 60 buttons instead of about 1,900). Keyboard selection scrolls its row into view through the list handle; a new search scrolls back to the top. The list uses `overscroll-none`.
- A backend-free browser regression (desktop and phone with touch) opens the real `EmojiReactionPopover`, checks that emojis show and only visible rows mount, scrolls to the last group, searches and clicks, and picks with the arrow keys and Enter.
- `apps/web/AGENTS.md` lists the new regression.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Message/tests/action-menu.test.tsx`
- `apps/web/src/lib/core/component/Emoji/browser-test/emoji-picker.browser.e2e.ts`
- `apps/web/src/lib/core/component/Emoji/browser-test/emoji-picker.html`
- `apps/web/src/lib/core/component/Emoji/browser-test/emoji-picker.tsx`
- `apps/web/src/lib/core/component/Emoji/browser-test/playwright.config.ts`
- `apps/web/src/lib/core/component/Emoji/emoji-rows.test.ts`

## Prior art

_not recorded_
