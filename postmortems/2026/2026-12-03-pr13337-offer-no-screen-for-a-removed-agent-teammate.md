---
pr: 13337
title: "fix(agent-screen): offer no Screen for a removed agent teammate"
date: 2026-12-03
area: "agent-screen"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-screen/core/watchable-harness.test.ts"
  - "apps/web/src/features/agent-screen/core/watchable-harness.ts"
  - "apps/web/src/features/agent-screen/screen-user-action.ts"
severity: user-facing
source: enriched
---

# fix(agent-screen): offer no Screen for a removed agent teammate

[#13337](https://github.com/macro-inc/macro/pull/13337), merged 2026-12-03.

## Symptom

A removed agent's DM header and member card could still offer its screen.

## Root cause

The screen action chose a harness without filtering deactivated agent accounts.

## Fix

`screen-user-action.ts` uses `watchableHarnessId` in `features/agent-screen/core/watchable-harness.ts`. The shared decision hides the screen action for a deactivated agent.

## How it was found

_not recorded_

## Prevention

`watchable-harness.test.ts` covers screen eligibility for active and removed agents.

## Prior art

None found.
