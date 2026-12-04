---
pr: 11310
title: "fix(routines): show one icon for a routine in its page and its top bar"
date: 2026-11-19
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity-appearance/AGENTS.md"
  - "apps/web/src/features/entity-appearance/entity-appearance.tsx"
  - "apps/web/src/features/routines/components/routine-editor.tsx"
  - "apps/web/src/features/routines/components/routine-icon.tsx"
  - "apps/web/src/features/routines/components/routine-run-button.tsx"
  - "apps/web/src/features/routines/routine-creator.test.tsx"
  - "apps/web/src/features/routines/routine-detail.test.tsx"
  - "apps/web/src/features/routines/routine-detail.tsx"
  - "apps/web/src/features/routines/views/routine-detail.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(routines): show one icon for a routine in its page and its top bar

[#11310](https://github.com/macro-inc/macro/pull/11310), merged 2026-11-19.

## Symptom

A routine's header tile and top bar could show different icons and colors.

## Root cause

The tile used a fixed clock, while the top bar resolved the routine type or saved appearance separately.

## Fix

Use `RoutineIcon` in both places. In `routines/components/routine-icon.tsx`, resolve the saved appearance or fall back to the first trigger's icon, then a clock if there is no trigger.

## How it was found

_not recorded_

## Prevention

`routines/routine-creator.test.tsx` and `routine-detail.test.tsx` cover the shared routine appearance.

## Prior art

None found.
