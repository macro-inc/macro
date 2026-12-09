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
source: enriched
---

# fix(desktop): keep the account name in Settings after an offline relaunch

[#12466](https://github.com/macro-inc/macro/pull/12466), merged 2026-11-30.

## Symptom

First Name and Last Name in native Account settings could be empty after an offline relaunch.

## Root cause

The viewer-scoped own-name query was not persisted, and its accessor discarded cached data in the refetch error state.

## Fix

`persistence-scopes.ts` persists the viewer-scoped key for seven days on native and excludes legacy unscoped keys. `user-name-self.ts` reads retained data after a failed refetch.

## How it was found

The native end-to-end check reproduced empty fields after offline relaunch, even with persistence alone.

## Prevention

`apps/web/src/lib/queries/persistence.test.ts` covers key scoping, and the native runner and driver add the offline Account settings check.

## Prior art

None found.
