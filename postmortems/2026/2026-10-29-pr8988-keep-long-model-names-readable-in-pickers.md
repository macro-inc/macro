---
pr: 8988
title: "fix(agents): keep long model names readable in pickers"
date: 2026-10-29
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/features/agents-view/views/MobileAgentPicker.tsx"
  - "apps/web/src/features/block-agent/component/AgentModelMenuItem.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): keep long model names readable in pickers

[#8988](https://github.com/macro-inc/macro/pull/8988), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Long model names were clipped in agent picker menus: the current Nemotron label needed 217px but its search-result label had 145px available.

MACRO-01a08bf6-fa65-7729-a62c-9343be5cbec9

## Fix

- Let ordinary model rows and effort submenu rows grow and wrap, including unbroken runtime names, configurable effort names, and the submenu's Use action.
- Wrap the same labels in touch sheets and cap the desktop agent trigger at 18rem or its available width, even when caller styles supply another max-width.
- Preserve existing native full-name title tooltips and compact session trigger sizes. Keep menus within their viewport caps; wrapping avoids overlapping neighboring splits.
- Document the behavior and browser verification in the web agent guide and AI chat guide.

The browser proof uses the real picker components with a sample runtime catalog, without creating hosted data. Interactive proof: https://wolf-macro-google:3109/. App preview against hosted dev: https://wolf-macro-google:3108/app/.

| Before | After |
| --- | --- |
|  |  |

[Touch sheet screenshot](https://raw.githubusercontent.com/macro-inc/macro/pr-assets/8988/verified-phone.png) · [Dark mode screenshot](https://raw.githubusercontent.com/macro-inc/macro/pr-assets/8988/after-dark-desktop.png)

[Effort label before](https://raw.githubusercontent.com/macro-inc/macro/pr-assets/8988/effort-before.png) · [Effort label after](https://raw.githubusercontent.com/macro-inc/macro/pr-assets/8988/effort-after.png)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
