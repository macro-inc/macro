---
pr: 7775
title: "fix(auth): sign the desktop app in instead of the browser"
date: 2026-10-08
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/primitives/session.ts"
  - "apps/web/src/features/auth/useSsoLogin.test.ts"
  - "apps/web/src/features/auth/useSsoLogin.ts"
  - "apps/web/src/features/auth/views/auth-view.test.tsx"
  - "apps/web/src/features/auth/views/auth-view.tsx"
  - "apps/web/src/lib/core/auth/native-auth.test.ts"
  - "apps/web/src/lib/core/auth/native-auth.ts"
severity: user-facing
source: backfilled
---

# fix(auth): sign the desktop app in instead of the browser

[#7775](https://github.com/macro-inc/macro/pull/7775), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Both defects got a failing test first.

- `auth-view.test.tsx` — a code arriving after mount is redeemed; redeemed only once
- `useSsoLogin.test.ts` — desktop opens the browser with a `macro:///login` callback and `is_mobile=true` through both the proxy and direct hosts; the webview stays put; destination is parked; a browser that won't open surfaces a failure
- `native-auth.test.ts` — opener invocation, failure settles the caller, callback URL shape

Verified locally: full `apps/web` suite 13392 passed / 1 failed, the one failure (`ReminderForm.test.tsx > carries a typed instant into Custom`) reproduces on a clean tree and is unrelated. `bun run check` clean (needs `NODE_OPTIONS=--max-old-space-size=8192`; it OOMs at the default heap).

## Prior art

_not recorded_
