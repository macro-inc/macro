---
pr: 9548
title: "fix(tabs): switch to the background tab holding a selected entity"
date: 2026-11-04
area: "tabs"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/components/app/tab-layout/tab-manager.ts"
  - "apps/web/src/components/app/tab-layout/tests/tab-layers.test.tsx"
  - "apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(tabs): switch to the background tab holding a selected entity

[#9548](https://github.com/macro-inc/macro/pull/9548), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

With desktop tabs, clicking a channel in the Chat rail could show a "Content already open" toast and do nothing else. It happens when another tab has that channel selected in its inline preview. The same applies to any entity selected in an inline preview in Home, Email, Tasks, or Drive.

Task: https://macro.com/app/task/01a1a7ba-1d40-7fb7-a44b-2b031b21d608

## Fix

Background tabs stay mounted, so their preview guards keep claiming their selection. The click found that claim, then activated the owning split, which is hidden in the parked tab. Nothing visibly changed.

Activating a preview held by a background tab now brings that tab up, focused on the holding split. The toast stays, as it does for other moves to an existing view, and now explains a switch that really happens.

Releasing the parked claim instead would not work: the block orchestrator allows one live mount per block, so the second view would render a "Content already open." placeholder.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/createPreviewSelectionGuard.test.tsx`
- `apps/web/src/components/app/tab-layout/tests/tab-layers.test.tsx`
- `apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts`

## Prior art

_not recorded_
