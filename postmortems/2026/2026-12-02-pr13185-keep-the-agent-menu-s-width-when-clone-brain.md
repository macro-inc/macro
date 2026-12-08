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
source: enriched
---

# fix(team-agents): keep the agent menu's width when Clone brain copies

[#13185](https://github.com/macro-inc/macro/pull/13185), merged 2026-12-02.

## Symptom

The agent action menu widened when Clone brain reported a completed copy and narrowed
when it expired.

## Root cause

The visible label alone set the menu item's width, and the copied state used a longer
label.

## Fix

`apps/web/src/features/settings/components/clone-brain-item.tsx` stacks hidden width
samples behind the visible label. `primitives/clone-brain.ts` supplies every state,
including a two-digit countdown sample, while accessible text follows only the active
label.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/components/clone-brain-item.test.tsx` checks that the
widest label determines the width across copy state changes.

## Prior art

None found.
