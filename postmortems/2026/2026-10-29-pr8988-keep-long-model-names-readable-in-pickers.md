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
source: enriched
---

# fix(agents): keep long model names readable in pickers

[#8988](https://github.com/macro-inc/macro/pull/8988), merged 2026-10-29.

## Symptom

Long model names clipped in agent model pickers and effort submenus.

## Root cause

`AgentModelMenuItem.tsx` constrained rows to a fixed height and truncated the label. The touch picker also truncated model names.

## Fix

Desktop catalog rows and the touch picker allow long labels to wrap, including unbroken strings. `AgentPicker.tsx` caps the desktop trigger's width and retains the full-name tooltip.

## How it was found

_not recorded_

## Prevention

`apps/web/AGENTS.md` records the picker layout rule for wrapped labels and bounded triggers.

## Prior art

- [#8865](https://github.com/macro-inc/macro/pull/8865): restored the shared model selector whose labels are adjusted here.
