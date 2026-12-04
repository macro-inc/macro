---
pr: 6021
title: "fix(editor): restyle markdown checkbox and align it with list bullets"
date: 2026-08-28
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/styles.css"
severity: user-facing
source: backfilled
---

# fix(editor): restyle markdown checkbox and align it with list bullets

[#6021](https://github.com/macro-inc/macro/pull/6021), merged 2026-08-28.

## Symptom

_not recorded_

## Root cause

The old checkbox was chunky — 2px outlines and square corners — and it didn't line up with bullets, because the two were positioned independently with hand-tuned offsets.

Their **centers** were already 0.018em apart (−0.85em vs −0.868em), effectively identical. But their **right edges** sat 0.28em apart (−0.65em vs −0.368em). With a large square marker the eye reads the edge, not the center, so the checkbox looked misaligned against text even though it was centered correctly — which is why nudging individual offsets never converged. Deriving both from one column fixes it structurally instead.

Resolved geometry — all three now share a center of **−0.9em**:

| Marker | left | span | center x | center y |
|---|---|---|---|---|
| bullet | −1.1em | −1.1 → −0.7 | −0.9em | 0.75em |
| checkbox | −1.4em | −1.4 → −0.4 | −0.9em | 0.75em |
| tick | −1.2em | 0.6 × 0.32 | −0.9em | 0.73em |

## Fix

Restyles the markdown checkbox and lines it up with list bullets, in `apps/web/src/lib/core/component/LexicalMarkdown/styles.css`.

**Checkbox styling**
- `2px outline` → `1.5px border`, plus `0.25em` corner radius and `box-sizing: border-box`. The outline→border switch is what makes the rounding reliable, since `outline` only follows `border-radius` on newer browsers.
- Unchecked outline is de-emphasized via `--color-ink-extra-muted`, the same token `listitemChecked` already uses.
- The tick is rebuilt and scaled to `0.6 × 0.32em` — 65% of the 1em box.

**Alignment**
- New shared marker column on `.md-list` (`--md-marker-width`, `--md-marker-gap`, and derived `left`, `center-x` and `center-y` values, all in `em`). Bullets and checkboxes both center on it.

## How it was found

_not recorded_

## Prevention

CSS-only — one file, no JS or theme changes. Prettier clean. Not visually verified by me — worth an eyeball across document lists, channel messages, and the static renderer.

## Prior art

_not recorded_
