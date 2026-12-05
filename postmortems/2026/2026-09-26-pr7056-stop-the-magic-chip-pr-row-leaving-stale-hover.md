---
pr: 7056
title: "fix(web): stop the magic chip PR row leaving stale hover patches"
date: 2026-09-26
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipPullRequest.tsx"
severity: user-facing
source: enriched
---

# fix(web): stop the magic chip PR row leaving stale hover patches

[#7056](https://github.com/macro-inc/macro/pull/7056), merged 2026-09-26.

## Symptom

Hovering a pull request row in a channel agent card could leave overlapping rectangles
of different shades.

## Root cause

The row layered the button's gradient hover and press overlays on a translucent
background. The report showed stale patches matching the old paint states.

## Fix

`apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipPullRequest.tsx`
uses a hover background color and disables the gradient overlay and transition.
`apps/web/src/features/block-agent/debug/Gallery.tsx` adds a finished card with a pull
request row.

## How it was found

A user supplied an image of the glitch, and the PR compared the patch colors with the
row's idle, hover, and pressed states.

## Prevention

No new regression test added.

## Prior art

None found.
