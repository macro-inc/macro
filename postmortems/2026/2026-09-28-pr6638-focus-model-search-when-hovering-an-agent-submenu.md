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
source: enriched
---

# fix(web): focus model search when hovering an agent submenu

[#6638](https://github.com/macro-inc/macro/pull/6638), merged 2026-09-28.

## Symptom

Hovering an agent in the new-conversation picker opened its model submenu but left typing focus on the agent row.

## Root cause

The submenu could dismiss if focus moved before its layer registered. Pointer movement on the parent trigger could also steal focus back.

## Fix

Enable `autoFocusSearch` in `AgentPicker.tsx` and defer search focus in `ModelCatalogPicker.tsx` until the submenu is ready. Reclaim focus if it returns to the trigger.

## How it was found

_not recorded_

## Prevention

`NewChatPage.test.tsx` covers hover-to-search focus. `ModelCatalogPicker.test.tsx` covers autofocus and focus recovery.

## Prior art

None found.
