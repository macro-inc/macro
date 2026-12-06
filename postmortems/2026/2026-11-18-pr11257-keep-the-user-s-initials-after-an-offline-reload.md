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
source: enriched
---

# fix(desktop): keep the user's initials after an offline reload

[#11257](https://github.com/macro-inc/macro/pull/11257), merged 2026-11-18.

## Symptom

After an offline desktop reload, the account avatar could show one initial instead of the user's full initials.

## Root cause

The name batch used by `user-name-cache.ts` was not persisted, even though the viewer identity query was.

## Fix

Fall back to the restored identity name for the current user when the name lookup fails. Other users still use the normal lookup path.

## How it was found

The reported initials discrepancy reproduced in the native offline reload test.

## Prevention

Add a cache fallback test in `user-name-cache.test.ts` and initial checks in `apps/web/tests/native/runner.ts`.

## Prior art

None found.
