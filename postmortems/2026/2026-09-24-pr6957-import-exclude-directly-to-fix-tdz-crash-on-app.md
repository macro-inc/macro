---
pr: 6957
title: "fix(command): import exclude directly to fix TDZ crash on app load"
date: 2026-09-24
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/useCommandItems.ts"
severity: user-facing
source: enriched
---

# fix(command): import exclude directly to fix TDZ crash on app load

[#6957](https://github.com/macro-inc/macro/pull/6957), merged 2026-09-24.

## Symptom

The web app failed during startup with a `ReferenceError` for a lexical binding used before initialization.

## Root cause

`useCommandItems.ts` imported `exclude` through the quick access barrel. A runtime import cycle reentered the module before `ALL_BUCKETS` was initialized.

## Fix

`useCommandItems.ts` imports `exclude` directly from `quickAccess/types`. The module can initialize before the command item's top-level `exclude` calls without going through the provider cycle.

## How it was found

The startup console reported a temporal dead zone error during module evaluation.

## Prevention

No new regression test added.

## Prior art

None found.
