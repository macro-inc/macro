---
pr: 8865
title: "fix(agents): restore the model selector and use it everywhere"
date: 2026-10-26
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/components/ModelSelector.tsx"
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/block-agent/component/EffortSelector.test.tsx"
  - "apps/web/src/features/block-agent/component/EffortSelector.tsx"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.test.tsx"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.tsx"
  - "apps/web/src/features/channel/Input/ComposerAddMenu.tsx"
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/features/settings/CursorConnectPage.test.tsx"
  - "apps/web/src/features/settings/Harness.test.tsx"
  - "apps/web/src/features/settings/components/cursor-default-model.tsx"
  - "apps/web/src/features/settings/tests/select-helpers.ts"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.model.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelEffortMenu.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelEffortMenu.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelSelector.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/modelCatalog.ts"
  - "apps/web/src/lib/core/util/composerMenuAnchor.test.ts"
  - "apps/web/src/lib/core/util/composerMenuAnchor.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/architecture/agent-effort.md"
severity: user-facing
source: enriched
---

# fix(agents): restore the model selector and use it everywhere

[#8865](https://github.com/macro-inc/macro/pull/8865), merged 2026-10-26.

## Symptom

Model and effort selection differed between chat, agent composers, and settings. The changed selector also removed search and effort from the model label.

## Root cause

Those surfaces used separate selection controls after the catalog was replaced by a wide popover and effort slider.

## Fix

Restore the earlier model catalog and effort selector components. Route chat, agent composers, and settings through the shared model selector.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8377](https://github.com/macro-inc/macro/pull/8377): introduced the selector and effort-slider redesign being reverted.
- [#8509](https://github.com/macro-inc/macro/pull/8509): followed up on that redesign.
