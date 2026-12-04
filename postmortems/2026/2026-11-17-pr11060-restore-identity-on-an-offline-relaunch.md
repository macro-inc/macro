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
source: enriched
---

# fix(desktop): restore identity on an offline relaunch

[#11060](https://github.com/macro-inc/macro/pull/11060), merged 2026-11-17.

## Symptom

Relaunching the desktop app with the API unavailable could leave account-gated views on
loading skeletons even with cached mail.

## Root cause

User-info query persistence was limited to iOS and Android, so the relaunched desktop
webview could not restore an identity.

## Fix

`apps/web/src/lib/queries/persistence-scopes.ts` persists user info on every native
Tauri platform. Desktop views can identify the account and render cached data after an
offline reload.

## How it was found

The native fixture reloaded offline and timed out waiting for All mail to appear.

## Prevention

`apps/web/src/lib/queries/persistence-scopes.desktop.test.ts` asserts desktop user-info
persistence. `apps/web/tests/native/runner.ts` verifies the offline reload using cached
mail.

## Prior art

None found.
