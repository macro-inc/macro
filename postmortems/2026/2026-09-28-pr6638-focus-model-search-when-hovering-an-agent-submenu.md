---
pr: 6638
title: "fix(web): focus model search when hovering an agent submenu"
date: 2026-09-28
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(web): focus model search when hovering an agent submenu

[#6638](https://github.com/macro-inc/macro/pull/6638), merged 2026-09-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `ModelCatalogMenu` accepts `autoFocusSearch` and focuses search on mount, reclaiming it if the trigger steals focus.
- The agent picker submenu enables that and prevents the submenu’s default first-item autofocus.
- Agent guide notes that the hovered catalog is immediately typable.

## How it was found

_not recorded_

## Prevention

- Vitest: catalog mount focus, blur reclaim, and NewChatPage hover-Cursor focus + filter.
- `just check` on the changed files.
- Browser: opened the agent picker, hovered an available agent, typed `son` without clicking the search field; the list filtered to Sonnet 5.

[agent_picker_hover_focuses_model_search.mp4](https://cursor.com/agents/bc-542bc3bd-ca86-4a81-a70d-1d563fdd9224/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fagent_picker_hover_focuses_model_search.mp4)
[After hover, typing son filters the model submenu](https://cursor.com/agents/bc-542bc3bd-ca86-4a81-a70d-1d563fdd9224/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fagent_picker_search_focused_after_hover.webp)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-542bc3bd-ca86-4a81-a70d-1d563fdd9224?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-542bc3bd-ca86-4a81-a70d-1d563fdd9224&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
