---
pr: 10216
title: "fix(emoji): size picker glyphs off the row, not the cell"
date: 2026-11-10
area: "emoji"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/Emoji/EmojiSelector.tsx"
  - "apps/web/src/lib/core/component/Emoji/browser-test/emoji-picker.browser.e2e.ts"
severity: user-facing
source: enriched
---

# fix(emoji): size picker glyphs off the row, not the cell

[#10216](https://github.com/macro-inc/macro/pull/10216), merged 2026-11-10.

## Symptom

In Firefox, a single emoji could grow to fill the picker and push the rest of the row out of view.

## Root cause

`EmojiSelector.tsx` sized glyphs with `90cqi` relative to their cells, while those cells could expand to fit their contents.

## Fix

`EmojiSelector` sizes glyphs from the row width and column count, using the row as the query container. Cell expansion no longer feeds back into glyph size.

## How it was found

The reported glyph measured about 250 px in a normal-size popover. Forcing a single wide cell reproduced the behavior.

## Prevention

`apps/web/src/lib/core/component/Emoji/browser-test/emoji-picker.browser.e2e.ts` checks six-cell proportions and that widening a cell leaves glyph size unchanged.

## Prior art

None found.
