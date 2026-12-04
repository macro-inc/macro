---
pr: 11257
title: "fix(desktop): keep the user's initials after an offline reload"
date: 2026-11-18
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/auth/user-name-cache.test.ts"
  - "apps/web/src/lib/queries/auth/user-name-cache.ts"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/runner.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): keep the user's initials after an offline reload

[#11257](https://github.com/macro-inc/macro/pull/11257), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Fixes https://github.com/macro-inc/macro/issues/11254

## Fix

The user-name cache resolves the viewer's own label from a name batch that isn't persisted, so after an offline relaunch the lookup fails and avatars fall back to the email's first letter. When that lookup fails, the cache now labels the viewer from the identity query, which the desktop app already restores from durable storage.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/fix-11254-name/evidence/after-native.log`: the full native offline suite passes, including the new "offline reload keeps the account name" check (unit: `after-unit.log`, 17/17)
- **Checks:** `just check`, `bun run test -- src/lib/queries/auth/user-name-cache.test.ts`, `bun run native:e2e` (Linux desktop build). `native:e2e:check` reports one existing error in `developmentProxy.ts`, unrelated to this change.

## Prior art

_not recorded_
