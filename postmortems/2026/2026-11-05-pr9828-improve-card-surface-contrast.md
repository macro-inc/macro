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
source: backfilled
---

# fix(kanban): improve card surface contrast

[#9828](https://github.com/macro-inc/macro/pull/9828), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Kanban cards blend into the board, while strong resting and hover outlines
make the cards visually distracting.

## Fix

- Advance boards one relative Layer and use its surface token for cards and inset token for lanes.
- Add a subtle frame-token border and medium resting shadow only in light themes.
- Keep dark card borders transparent and preserve card geometry, drag states, and pending states.
- Preserve resolved backgrounds and surface tokens in card and lane drag previews.
- Cover drag previews moving between contrasting surfaces with regression tests.
- Document the Layer-based surfaces and require existing semantic tokens instead of local color mixes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/drag-drop/drag-preview.test.ts`

## Prior art

_not recorded_
