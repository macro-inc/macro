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
source: enriched
---

# fix(md): keep the reading position when the comment margin opens

[#6867](https://github.com/macro-inc/macro/pull/6867), merged 2026-09-23.

## Symptom

Adding a first Markdown comment could leave both the selected text and the comment card out of view.

## Root cause

The new margin narrowed the text column while preserving the old raw scroll offset. The card position used offsets from a different coordinate space than the margin.

## Fix

Capture a reading anchor in `Notebook.tsx` before layout changes and restore it after reflow. In `commentLayout.ts`, position cards relative to the margin's bounding box and recalculate on resize.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-md/component/scrollAnchor.test.ts` covers scroll anchor behavior.

## Prior art

None found.
