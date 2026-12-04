---
pr: 11991
title: "fix(split-layout): focus a split already showing a Shift-click target"
date: 2026-11-24
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/claimed-replace.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(split-layout): focus a split already showing a Shift-click target

[#11991](https://github.com/macro-inc/macro/pull/11991), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Shift-click goes through `openWithSplit` with `preferNewSplit`, then `createNewSplit`. The layout's entity reuse (`findOpenView`) can't see a hosted detail, so `createNewSplit` asks the router for a new pane. The router's placement hands the open to the pane that already shows the target, the visit commits there, and nothing activated that pane, so the click looked dead.

`createNewSplit` now activates the split the open landed in when it is one that existed before the open and the caller asked for activation. It waits for the navigation to settle, so opens that commit asynchronously are covered too. This is the counterpart of the replace-path fix in `openWithSplit`, which activates the source before a replace so the router's yield to the claiming pane sticks.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/claimed-replace.test.ts`

## Prior art

_not recorded_
