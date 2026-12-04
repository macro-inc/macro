---
pr: 6867
title: "fix(md): keep the reading position when the comment margin opens"
date: 2026-09-23
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/commentLayout.ts"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/block-md/component/scrollAnchor.test.ts"
  - "apps/web/src/features/block-md/component/scrollAnchor.ts"
severity: user-facing
source: backfilled
---

# fix(md): keep the reading position when the comment margin opens

[#6867](https://github.com/macro-inc/macro/pull/6867), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Creating the first comment on a markdown document left both the anchor text and the new comment card off screen. Two bugs were behind that; this PR fixes both.

**Approach**

- *Reading position.* The first comment switches `Notebook` from its no-comment layout to a comment-margin layout. That narrows the text column and reflows the document while `scrollTop` stays the same, so the selected text slides out of view. Browser scroll anchoring doesn't help here: the switch changes padding and margins on the anchor's ancestors, which suppresses it. The notebook now records a scroll anchor in a `createComputed` before the new classes are applied, and restores it in an effect afterwards. The anchor is the on-screen selection if there is one. Otherwise it is the caret position at the top edge of the viewport, falling back to the first visible block (`scrollAnchor.ts`). The same logic covers any layout-mode change, including window resizes across the breakpoints.
- *Card position.* `commentLayout` placed each card at the mark's viewport top plus a `scrollY` signal, minus the top of `[data-block-content]`. Both of those were tracked by listeners attached to `md.commentMargin`'s ancestors when the effect first ran. On the dev build that scroll listener was never registered: the scroller had no passive scroll listener. So `scrollY` stayed 0, and every card was placed as if the document were unscrolled; in the repro the card was 3,500px above its mark. Mark tops are now measured against the comment margin element itself, which scrolls with the document, so no scroll or container tracking is needed. A `ResizeObserver` on the margin re-measures once it goes from `display:none` to laid out.

**Related work**

The card-position fix also fixes the "inline comments are way out of position relative to anchor text" task; the same root cause was confirmed against that task's repro. On main a card also stayed stuck when content shifted above its mark without a Lexical update or a scroll (e.g. 400px inserted above the editor), until the next scroll. With this branch the card follows the mark after a fresh load, after that shift, and after a reflow that keeps the height the same. That task gets no separate PR.

A draft comment's mark can be saved into the document when the draft is abandoned: an old `draft` mark with thread id `-1` was still in my scratch document after reload. That behavior already existed and this PR leaves it alone.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/scrollAnchor.test.ts`

## Prior art

_not recorded_
