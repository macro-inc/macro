---
pr: 12557
title: "fix(routines): match the routine tile colour between the list and the routine page"
date: 2026-12-02
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/features/routines/components/routine-card.tsx"
  - "apps/web/src/features/routines/components/routine-editor.tsx"
  - "apps/web/src/features/routines/components/routine-icon.test.tsx"
  - "apps/web/src/features/routines/components/routine-icon.tsx"
  - "apps/web/src/features/routines/components/routine-row.tsx"
  - "apps/web/src/features/routines/routine-creator.test.tsx"
  - "apps/web/src/features/routines/routine-detail.test.tsx"
  - "apps/web/src/features/routines/views/routine-detail.tsx"
  - "apps/web/src/features/routines/views/routine-new.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(routines): match the routine tile colour between the list and the routine page

[#12557](https://github.com/macro-inc/macro/pull/12557), merged 2026-12-02.

## Symptom

The same routine's tile could have different colors in its list and detail page. An off routine could retain a colored glyph on a gray tile.

## Root cause

The detail page used a fixed accent tile while the list used trigger and appearance colors. The glyph could apply its own color independently.

## Fix

Share `RoutineTile` from `routines/components/routine-icon.tsx` between list and detail. Resolve the tile and glyph tint together, including the off state.

## How it was found

_not recorded_

## Prevention

`routine-icon.test.tsx`, `routine-creator.test.tsx`, and `routine-detail.test.tsx` cover the shared appearance.

## Prior art

- [#11310](https://github.com/macro-inc/macro/pull/11310): Shared the routine icon between its page and top bar.
