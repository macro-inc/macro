---
pr: 5601
title: "fix(launcher): make search mode better"
date: 2026-08-12
area: "launcher"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/Launcher.tsx"
severity: user-facing
source: enriched
---

# fix(launcher): make search mode better

[#5601](https://github.com/macro-inc/macro/pull/5601), merged 2026-08-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`Launcher.tsx` registers a scoped slash hotkey that toggles search mode even when the input has focus. The launcher also removes its inline Escape handler.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
