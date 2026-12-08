---
pr: 10701
title: "fix(agents): name the model behind a runtime's default choice"
date: 2026-11-16
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ModelSelector.tsx"
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/features/agents-view/views/MobileAgentPicker.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/component/compose-agent-session-options.ts"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.tsx"
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/lib/core/component/AI/constant/model-label.test.ts"
  - "apps/web/src/lib/core/component/AI/constant/model-label.ts"
severity: user-facing
source: enriched
---

# fix(agents): name the model behind a runtime's default choice

[#10701](https://github.com/macro-inc/macro/pull/10701), merged 2026-11-16.

## Symptom

An agent's default model appeared simply as “default” in settings and pickers.

## Root cause

The label formatter used the catalog ID and name without reading the runtime description that identified the resolved model.

## Fix

`model-label.ts` reads the resolved default from catalog descriptions and exposes `catalogModelLabel`. Agent pickers, settings, and composers use the resolved label.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/AI/constant/model-label.test.ts` and `apps/web/src/features/settings/Agents.test.tsx` cover default labels.

## Prior art

None found.
