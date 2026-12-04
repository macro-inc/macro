---
pr: 11060
title: "fix(desktop): restore identity on an offline relaunch"
date: 2026-11-17
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/persistence-scopes.desktop.test.ts"
  - "apps/web/src/lib/queries/persistence-scopes.ts"
  - "apps/web/src/lib/queries/persistence.test.ts"
  - "apps/web/src/lib/queries/storage/documentLoad/sync-document-context.test.ts"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/fixtures/server.ts"
  - "apps/web/tests/native/runner.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): restore identity on an offline relaunch

[#11060](https://github.com/macro-inc/macro/pull/11060), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Fixes https://github.com/macro-inc/macro/issues/11053

## Fix

The user-info query was persisted only on iOS and Android, so a desktop reload with the API down had no identity and every account-gated view waited forever on a fetch that could not succeed; it is now persisted and restored in every native (Tauri) app, web unchanged. The native E2E suite gains an offline-reload step, and its fixture answers the startup requests it had fallen behind on.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** /home/eric/state/factories/desktop-factory/log/fixes/offline-reload-cache/evidence/after-native-e2e.log: full `native:e2e` passes, including "PASS: offline reload renders mail from the native cache" with no request reaching the API
- **Checks:** `just check`, `bun run check`, `bun run test -- src/lib/queries/persistence src/lib/queries/auth src/lib/queries/storage/documentLoad` (145 pass, new desktop persistence test included), `bun run native:e2e:fixtures` (46 pass), `bun run native:e2e`. `native:e2e:check` still fails on a type error already on main in `src/lib/core/constant/developmentProxy.ts`, which this change does not touch.

## Prior art

_not recorded_
