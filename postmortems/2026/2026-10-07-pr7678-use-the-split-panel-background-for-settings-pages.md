---
pr: 7678
title: "fix(settings): use the split panel background for settings pages"
date: 2026-10-07
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Bots/BotCreatePage.tsx"
  - "apps/web/src/features/channel/Bots/BotDetailPage.tsx"
  - "apps/web/src/features/settings/components/settings-sidebar.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
severity: user-facing
source: backfilled
---

# fix(settings): use the split panel background for settings pages

[#7678](https://github.com/macro-inc/macro/pull/7678), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

I opened a document split next to Settings on the Cloud stack and sampled pixels from each split, swapping which one had focus:

| Theme / focused split | Document | Settings nav + page |
| --- | --- | --- |
| Light, settings focused | 246 | 255 |
| Light, document focused | 255 | 246 |
| Dark, document focused | 15 | 10 |

The focused split is the same color whether it's settings or a document, and so is the unfocused one. `just check` passes.

[Light theme, document focused](https://cursor.com/agents/bc-a001f99e-3537-446d-81ca-cc6c920a9b62/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Flight-doc-focused.webp)
[Light theme, settings focused](https://cursor.com/agents/bc-a001f99e-3537-446d-81ca-cc6c920a9b62/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Flight-settings-focused.webp)
[Dark theme, document focused](https://cursor.com/agents/bc-a001f99e-3537-446d-81ca-cc6c920a9b62/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdark-doc-focused.webp)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-a001f99e-3537-446d-81ca-cc6c920a9b62?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-a001f99e-3537-446d-81ca-cc6c920a9b62&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
