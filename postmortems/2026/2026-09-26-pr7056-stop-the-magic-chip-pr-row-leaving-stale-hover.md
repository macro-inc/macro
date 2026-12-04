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
source: backfilled
---

# fix(web): stop the magic chip PR row leaving stale hover patches

[#7056](https://github.com/macro-inc/macro/pull/7056), merged 2026-09-26.

## Symptom

Hovering the pull request row at the bottom of an agent card in a channel showed overlapping gray rectangles instead of a single hover fill.

[Reported glitch](https://cursor.com/agents/bc-1376b4f9-da1c-473f-8922-5a184d2534a0/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Freported-glitch.png)

I measured the pixels in the report. The row's plain fill is `#ef` (`bg-hover` alone), normal hover is `#e8` (the button's `overlay-hover` gradient on top of that), and the dark patches are `#d7`, which matches the pressed `overlay-active` state. So one element was showing its idle, hover, and pressed paint at the same time, in rectangles lined up with its text and icon boxes. That points to stale paint: the gradient `background-image` overlay wasn't repainted across the whole row, while the text boxes, whose color transitions on hover, were. This row is the only button that stacks the gradient overlay on a translucent `bg-hover` background color.

## Root cause

_not recorded_

## Fix

- The row's hover now changes its own background color (`bg-hover` to `bg-active`) instead of layering the gradient overlay (`bg-none` on hover and active), and it has no color transition.
- The agent UI gallery (`/app/debug/agent-ui`) now includes a finished magic chip with a pull request row.

## How it was found

_not recorded_

## Prevention

- I couldn't reproduce the glitch locally in Chrome, Firefox 156, or Playwright WebKit, either in the gallery or in a real channel message with a magic chip. So this fix is based on the pixel analysis above and hasn't been confirmed on the reporter's machine.
- In a real local channel message, computed styles in WebKit and Chromium show hover changing `background-color` from 3% to 6% ink, with `background-image: none` and `transition: none`.
- `vitest` for the MagicChip suite passes (49 tests). `just check` and `bun run check` are clean.

[Idle](https://cursor.com/agents/bc-1376b4f9-da1c-473f-8922-5a184d2534a0/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fpr-row-idle-after-fix.png)
[Hover](https://cursor.com/agents/bc-1376b4f9-da1c-473f-8922-5a184d2534a0/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fpr-row-hover-after-fix.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-1376b4f9-da1c-473f-8922-5a184d2534a0?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-1376b4f9-da1c-473f-8922-5a184d2534a0&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
