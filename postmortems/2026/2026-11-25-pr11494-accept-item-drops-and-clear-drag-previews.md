---
pr: 11494
title: "fix(composer): accept item drops and clear drag previews"
date: 2026-11-25
area: "composer"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/AGENTS.md"
  - "apps/web/src/components/app/CLAUDE.md"
  - "apps/web/src/components/app/ItemDragAndDrop.tsx"
  - "apps/web/src/components/app/item-drag-sensor.test.tsx"
  - "apps/web/src/components/app/item-drag-sensor.ts"
  - "apps/web/src/components/drag-drop/AGENTS.md"
  - "apps/web/src/components/drag-drop/CLAUDE.md"
  - "apps/web/src/components/drag-drop/create-reorder.test.tsx"
  - "apps/web/src/components/drag-drop/create-reorder.ts"
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/components/mobile-composer/root.tsx"
  - "apps/web/src/features/block-agent/AGENTS.md"
  - "apps/web/src/features/block-agent/CLAUDE.md"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/features/entity/AGENTS.md"
  - "apps/web/src/features/entity/CLAUDE.md"
  - "apps/web/src/features/entity/types/drag.ts"
  - "apps/web/src/lib/core/component/AI/AGENTS.md"
  - "apps/web/src/lib/core/component/AI/CLAUDE.md"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.tsx"
  - "apps/web/src/lib/core/component/AI/primitives/create-composer-item-drop.test.tsx"
  - "apps/web/src/lib/core/component/AI/primitives/create-composer-item-drop.ts"
  - "apps/web/src/lib/graphql-cache/generated/entity-resolver-schema.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/home.md"
severity: user-facing
source: enriched
---

# fix(composer): accept item drops and clear drag previews

[#11494](https://github.com/macro-inc/macro/pull/11494), merged 2026-11-25.

## Symptom

Dropping a library item onto an AI composer did nothing. A missed release or failed drop handler could leave the drag preview active.

## Root cause

Composers handled native files but did not register as destinations for app-item dragging. Drag termination depended on the ordinary release flow.

## Fix

Register composer surfaces through `create-composer-item-drop.ts` and insert supported items as mention context. Centralize drag activation and cleanup in `item-drag-sensor.ts`, including failed deliveries.

## How it was found

_not recorded_

## Prevention

Add `item-drag-sensor.test.tsx` and `create-composer-item-drop.test.tsx`, and extend `ChatComposer.test.tsx` for item drops.

## Prior art

None found.
