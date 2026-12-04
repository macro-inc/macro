---
pr: 13185
title: "fix(team-agents): keep the agent menu's width when Clone brain copies"
date: 2026-12-02
area: "team-agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/components/clone-brain-item.test.tsx"
  - "apps/web/src/features/settings/components/clone-brain-item.tsx"
  - "apps/web/src/features/settings/primitives/clone-brain.ts"
severity: user-facing
source: backfilled
---

# fix(team-agents): keep the agent menu's width when Clone brain copies

[#13185](https://github.com/macro-inc/macro/pull/13185), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

The agent's ⋯ menu (Change voice / Clone brain / Remove agent) widened when Clone brain turned into "Copied · expires in 10 min", and narrowed again when the copy expired.

## Fix

- `CloneBrainLabel` stacks the shown label in one grid cell with every label the item can show (`createCloneBrain().labels()`: idle, copying, copied at two-digit minutes, failed), the others `invisible` and `aria-hidden`. The item is always as wide as its widest state, so the menu keeps its width.
- Used by all three variants: the settings dropdown, the DM's context menu, and the phone sheet.
- The accessible name and the `aria-live` announcement are only the shown label.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/components/clone-brain-item.test.tsx`

## Prior art

_not recorded_
