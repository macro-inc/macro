---
pr: 12466
title: "fix(desktop): keep the account name in Settings after an offline relaunch"
date: 2026-11-30
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/auth/user-name-self.ts"
  - "apps/web/src/lib/queries/persistence-scopes.ts"
  - "apps/web/src/lib/queries/persistence.test.ts"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/runner.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): keep the account name in Settings after an offline relaunch

[#12466](https://github.com/macro-inc/macro/pull/12466), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-54: Settings > Account shows empty First Name and Last Name after an offline reload

## Fix

Account settings reads only the own-name query, which was not persisted on desktop and whose hook dropped its data once an offline refetch failed. This persists the viewer-scoped own-name query on native beside the identity (7-day expiry, cleared on logout, never the unscoped legacy key) and keeps its data through a failed refetch.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-54/evidence/after-native-e2e.log`: `bun run native:e2e` exits 0 with `PASS: offline reload keeps the account name`, which now opens Settings > Account after the offline reload
- **Checks:** `just check`, web `tsc` (typescript-native), `bunx vitest run src/lib/queries/auth src/lib/queries/persistence src/lib/queries/client.persistence src/features/settings` (693 passed, including the updated persistence scope tests), `bun run native:e2e`

## Prior art

_not recorded_
