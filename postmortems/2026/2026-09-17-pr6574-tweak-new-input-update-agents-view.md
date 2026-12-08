---
pr: 6574
title: "fix(agents/app views): tweak new input, update agents view"
date: 2026-09-17
area: "agents/app views"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/features/agents-view/agents-view.css"
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/components/ModelSelector.test.tsx"
  - "apps/web/src/features/agents-view/components/ModelSelector.tsx"
  - "apps/web/src/features/agents-view/components/Topbar.test.tsx"
  - "apps/web/src/features/agents-view/components/Topbar.tsx"
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.test.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/EmptyChatState.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents/app views): tweak new input, update agents view

[#6574](https://github.com/macro-inc/macro/pull/6574), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`ChatComposer.tsx` measures the editor layout and uses the shared composer layout utility. `AgentSessionPane.tsx` integrates session commands and the side panel, while `Topbar.tsx` adopts the split panel primitives.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
