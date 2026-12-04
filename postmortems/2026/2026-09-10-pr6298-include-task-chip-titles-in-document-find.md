---
pr: 6298
title: "fix(md): include task chip titles in document find"
date: 2026-09-10
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlight.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlightTarget.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlightTarget.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: backfilled
---

# fix(md): include task chip titles in document find

[#6298](https://github.com/macro-inc/macro/pull/6298), merged 2026-09-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Include document mentions (task chips, doc/channel refs, skills, …) in the in-document find index via their stored title
- Highlight the matching substring inside the chip pill (fallback: the whole chip when the title is collapsed)
- Count matches from search results, not from successful highlight geometry, so a hit still appears even if overlay math fails
- Replace is unchanged: mention nodes are not `TextNode`s, so find/replace still no-ops on chips

## How it was found

_not recorded_

## Prevention

- Unit: find matches a substring in a task mention title; regular paragraph text still matches; user mentions stay ignored
- Unit: highlight ranges land on the chip title text, and collapsed chips fall back to the whole element
- Browser: created a doc with an inline task chip `ZebraWidgetFindHit`, Ctrl+F `ZebraWidget` → **1 of 1 match** with the title highlighted; regular text search still works

[Find bar showing 1 of 1 match on a task chip](https://cursor.com/agents/bc-ead8b094-2f83-4886-9e47-9c9940285184/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Ffind_bar_task_chip_one_match.webp)
[ctrl_f_finds_task_chip_title.mp4](https://cursor.com/agents/bc-ead8b094-2f83-4886-9e47-9c9940285184/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fctrl_f_finds_task_chip_title.mp4)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-ead8b094-2f83-4886-9e47-9c9940285184?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-ead8b094-2f83-4886-9e47-9c9940285184&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
