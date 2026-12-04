---
pr: 7661
title: "fix(md): keep the outline rail out of the checkbox gutter"
date: 2026-10-07
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/MarkdownOutline.test.ts"
  - "apps/web/src/features/block-md/component/MarkdownOutline.tsx"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/lib/core/component/HoverCard.test.tsx"
  - "apps/web/src/lib/core/component/HoverCard.tsx"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: backfilled
---

# fix(md): keep the outline rail out of the checkbox gutter

[#7661](https://github.com/macro-inc/macro/pull/7661), merged 2026-10-07.

## Symptom

At certain widths the floating outline navigator in a markdown block gets in the way of ticking checkboxes. Two separate overlaps caused it.

**The rail itself.** `Notebook` showed the rail whenever the notebook was at least 880px wide and pinned it 16px from the notebook's left edge. That 880px assumed the text column is centred, which only holds without margin comments. `CommentLayoutMode.md` / `.xs` pin the column to the container padding instead, leaving a 24–32px margin while the notebook stays well over 880px — so the rail landed on top of the checklist markers. Those markers are `li::before` boxes drawn outside the list item, flush with the column's left edge, so the rail took the click that would tick one.

**The heading preview.** The `w-80` preview opens to the right of the rail and always covers the column's left edge. Kobalte kept it open while the pointer was inside it, so a pointer travelling from the rail to a checkbox got trapped in the card and its click was swallowed — independent of the comment layout.

## Root cause

_not recorded_

## Fix

- Gate the rail on the *measured* width of the margin left of the text column (`outlineFitsGutter`) instead of the notebook's width, and observe `contentRef` so a comment layout change remeasures it. For a centred column this is the same 880px threshold as before; with comments pushing the column left, the rail now stays hidden.
- Add an opt-in `passThroughPointerEvents` to the shared `HoverCard` and use it for the heading preview. Kobalte's dismissable layer writes `pointer-events: auto` onto the content element and positions it inside a wrapper of its own, so this needs both an `!` utility on the content and the wrapper handled imperatively.
- Update the markdown-outline section of the app agent guide.

## How it was found

_not recorded_

## Prevention

Unit tests for `outlineFitsGutter` and for the new `HoverCard` prop (`18 passed`), plus the existing hover-card consumer suites (`33 passed`). `just check` and `tsc --noEmit` are clean.

Exercised against the local stack in a real browser, driving the pointer and reading `elementFromPoint` at the click target. Instrumented click probes, same document and interaction on both sides:

| | pre-fix | post-fix |
| --- | --- | --- |
| checkbox under the open preview | `toggled=false`, topmost is the preview's `<p>` | `toggled=true`, topmost is the `li` |
| checkbox beside the rail, comment layout (24px margin) | `toggled=false`, topmost is a rail tick | rail hidden, `toggled=true` |

Width sweep post-fix — the rail appears at the same notebook width as before and always keeps clearance from the marker:

```
notebook 787  | gutter 24    | rail hidden
notebook 877  | gutter 54.5  | rail hidden
notebook 887  | gutter 59.5  | rail shown | 17px clear of the checkbox
notebook 1087 | gutter 159.5 | rail shown | 117px clear of the checkbox
```

Preview case, before and after. The pointer rests on a checkbox the preview covers and clicks: on the left the card stays parked over the checklist and nothing happens; on the right it releases the pointer, so it dismisses as the pointer leaves the rail and the click reaches the checkbox.

[outline-preview-blocks-checkbox.mp4](https://cursor.com/agents/bc-3af2ec40-7966-489d-bddf-7d7ac0331121/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Foutline-preview-blocks-checkbox.mp4)

Rail case, same document width with a margin comment. Left: the ticks sit on the checkbox column beside "Delta". Right: no rail, and the clicked checkbox ticks.

[Outline rail overlapping the checkbox column before the fix, absent after it](https://cursor.com/agents/bc-3af2ec40-7966-489d-bddf-7d7ac0331121/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Foutline-rail-overlap.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-3af2ec40-7966-489d-bddf-7d7ac0331121?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-3af2ec40-7966-489d-bddf-7d7ac0331121&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
