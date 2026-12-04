---
pr: 8509
title: "fix(agents): apply effort slider choice when the selector closes"
date: 2026-10-22
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/EffortSelector.test.tsx"
  - "apps/web/src/features/block-agent/component/EffortSelector.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): apply effort slider choice when the selector closes

[#8509](https://github.com/macro-inc/macro/pull/8509), merged 2026-10-22.

## Symptom

Dragging the desktop reasoning-effort slider could reconfigure the agent session at every step.

## Root cause

The slider in `EffortSelector.tsx` called `onChange` directly while the user moved it.

## Fix

Stage the selected effort in local state and display it in the dial and label. On close, commit once if the choice is valid and differs from the current effort.

## How it was found

_not recorded_

## Prevention

Update `EffortSelector.test.tsx` to check delayed commit and no change when the slider returns to its original value.

## Prior art

None found.
