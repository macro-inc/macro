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
source: enriched
---

# fix(auth): sign the desktop app in instead of the browser

[#7775](https://github.com/macro-inc/macro/pull/7775), merged 2026-10-08.

## Symptom

Google sign-in could complete in a browser while the already-open desktop app stayed signed out.

## Root cause

The auth view read the return code once on mount. A query-only deep link updated the code without remounting, and desktop fell through to browser navigation.

## Fix

Reactively redeem each code at most once in `apps/web/src/features/auth/primitives/session.ts`. Select native desktop authentication explicitly so the flow returns to the app.

## How it was found

The PR body records a production sign-in attempt with a valid callback that still left the app signed out.

## Prevention

Cover delayed codes and native routing in `auth-view.test.tsx`, `useSsoLogin.test.ts`, and `native-auth.test.ts`.

## Prior art

None found.
