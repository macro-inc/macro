---
pr: 9828
title: "fix(kanban): improve card surface contrast"
date: 2026-11-05
area: "kanban"
crates:
  - "web"
paths:
  - ".agents/rules/web/ui.md"
  - "apps/web/src/components/drag-drop/drag-preview.test.ts"
  - "apps/web/src/components/drag-drop/drag-preview.ts"
  - "apps/web/src/components/kanban/kanban.tsx"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(kanban): improve card surface contrast

[#9828](https://github.com/macro-inc/macro/pull/9828), merged 2026-11-05.

## Symptom

Kanban card surfaces blended into the board while strong borders made resting and hovered cards visually prominent.

## Root cause

The board and lanes used local color treatments, and drag previews did not inherit the source layer colors.

## Fix

Advance the board's `Layer` in `kanban.tsx` and use semantic surface, inset and frame tokens. Copy resolved fill and surface tokens into the overlay in `drag-preview.ts`.

## How it was found

_not recorded_

## Prevention

Add cross-surface preview coverage in `components/drag-drop/drag-preview.test.ts`.

## Prior art

None found.
