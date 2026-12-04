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
source: backfilled
---

# fix(composer): accept item drops and clear drag previews

[#11494](https://github.com/macro-inc/macro/pull/11494), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Dragging a library item onto an AI composer did nothing: composers handled native file drops, but app rows use a separate drag system. A missed mouse release or a throwing drop handler could also leave the drag preview active.

## Fix

A shared composer drop primitive registers each composer surface and inserts the same mention nodes used by its library picker. The item drag sensor owns activation and termination, with cleanup even when delivery fails.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/item-drag-sensor.test.tsx`
- `apps/web/src/components/drag-drop/create-reorder.test.tsx`
- `apps/web/src/features/agents-view/components/ChatComposer.test.tsx`
- `apps/web/src/lib/core/component/AI/primitives/create-composer-item-drop.test.tsx`

## Prior art

_not recorded_
