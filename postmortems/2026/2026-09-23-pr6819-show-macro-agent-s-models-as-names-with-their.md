---
pr: 6819
title: "fix(web): show Macro Agent's models as names with their provider logo"
date: 2026-09-23
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ModelSelector.test.tsx"
  - "apps/web/src/features/agents-view/components/ModelSelector.tsx"
  - "apps/web/src/features/agents-view/components/model-label.ts"
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/features/block-agent/component/compose-agent-session-options.ts"
  - "apps/web/src/features/block-agent/component/parts/ControlPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/ControlPart.tsx"
  - "apps/web/src/features/block-agent/component/parts/SubagentToolCall.tsx"
  - "apps/web/src/features/block-agent/component/sidepanel/AgentSidePanelSections.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.test.tsx"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.tsx"
  - "apps/web/src/lib/core/component/AI/component/ProviderIcon.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/modelCatalog.ts"
  - "apps/web/src/lib/core/component/AI/constant/model-label.test.ts"
  - "apps/web/src/lib/core/component/AI/constant/model-label.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/create-magic-chip-model.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/presentation.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(web): show Macro Agent's models as names with their provider logo

[#6819](https://github.com/macro-inc/macro/pull/6819), merged 2026-09-23.

## Symptom

The agent composer and session UI showed raw model slugs and omitted provider icons.

## Root cause

The runtime used each model ID as its display name, and the affected UI printed that value directly.

## Fix

Share `modelLabel` across the agent surfaces and derive a readable label when the runtime name repeats the ID. Use the shared provider icon and allow model search to match IDs.

## How it was found

_not recorded_

## Prevention

Added label and desktop/mobile selector coverage in `model-label.test.ts` and `AgentModelSelector.test.tsx`.

## Prior art

None found.
