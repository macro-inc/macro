---
pr: 12389
title: "fix(desktop): skip replaced persistent hotkeys in the duplicate-token warning"
date: 2026-11-28
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/hotkey/hotkeys.test.ts"
  - "apps/web/src/lib/core/hotkey/hotkeys.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): skip replaced persistent hotkeys in the duplicate-token warning

[#12389](https://github.com/macro-inc/macro/pull/12389), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-10: Switching between Customers and Email warns that entity.step hotkey tokens are registered twice (Down vs Move down)

## Fix

A soup view leaves its j/k commands (`disposeWithOwner: false`) on the split scope, and the next view's list replaces them with its own override registration, but the duplicate-token check ran before that replacement and counted them as a conflict. The check now skips persistent commands that the override replaces, so real conflicts between live commands still warn.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-10/evidence/after-unit.txt`: all hotkey tests pass (39/39), including the new case, and the existing test that a same-scope conflict between live commands still warns.
- **Checks:** `just check`, `bun run check` (apps/web), `bunx vitest run src/components/list src/features/next-soup src/features/soup src/lib/core/hotkey` (888 passed)

## Prior art

_not recorded_
