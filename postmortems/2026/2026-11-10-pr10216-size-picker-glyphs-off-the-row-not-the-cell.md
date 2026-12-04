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
source: backfilled
---

# fix(emoji): size picker glyphs off the row, not the cell

[#10216](https://github.com/macro-inc/macro/pull/10216), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

A user on Firefox opened the emoji reaction picker and got a single emoji
filling the whole popover, scrollable, with the rest of the grid pushed off to
the right. It did not reproduce elsewhere.

Measuring the reported rendering pins it down: the popover was the usual
258×315px, but the emoji glyph was ~250px instead of ~30px, starting at the
content's left edge and clipped at the popover's right edge. That is a row that
resolved to one full-width cell rather than six.

The picker made each **cell** a container query container and sized its glyph at
`90cqi` — 90% of the cell. A cell's width comes from `1fr` track sizing, which
the cell's own contents can push out, so the glyph and its cell sized each
other. The loop has no single answer: any width the pair agrees on is
self-consistent, so a row can settle on one full-width cell just as legitimately
as on six. Forcing a row to a single cell against the old code reproduces the
report exactly, at a 217.8px glyph.

`90cqi` has a second, latent failure for the same reason: if the cell ever stops
being a valid query container, the unit falls back to the small viewport and the
glyph becomes ~1260px.

[Three pickers: healthy, the reported symptom, and the same collapsed row after the fix](https://cursor.com/agents/bc-6385ed75-3c4e-41d6-9843-c660440c970e/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Femoji-picker-failure-mode.png)

## Fix

The row, not the cell, becomes the query container. A row is a block-level box
whose inline size comes from its containing block alone, so nothing it holds can
change it — the loop is gone rather than merely harder to hit.

```
before:  glyph ← 90% of cell ← 1fr track ← cell contents ← glyph   (circular)
after:   glyph ← share of row ← containing block                   (one way)
```

Each glyph is now its share of the row, which computes to the same 30.3px as
before, on every surface and column count. `minmax(0, 1fr)` additionally keeps a
cell's contents out of its track's minimum, so a cell cannot be widened by what
it holds either.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/Emoji/browser-test/emoji-picker.browser.e2e.ts`

## Prior art

_not recorded_
