---
pr: 5553
title: "fix(ios): stop repeated re-auth on iOS \u2014 only latch definitive refresh rejections"
date: 2026-08-11
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/features/auth/Login.tsx"
  - "apps/web/src/features/auth/useSsoLogin.ts"
  - "apps/web/src/lib/core/context/user.test.ts"
  - "apps/web/src/lib/core/context/user.ts"
  - "apps/web/src/lib/core/util/fetchWithToken.spec.ts"
  - "apps/web/src/lib/core/util/fetchWithToken.ts"
  - "apps/web/src/lib/queries/auth/user-info.ts"
  - "apps/web/src/lib/queries/persistence-scopes.ts"
  - "apps/web/src/lib/queries/persistence.test.ts"
  - "apps/web/src/lib/queries/persistence.ts"
  - "apps/web/src/routes/BasePath.test.tsx"
  - "apps/web/src/routes/BasePath.tsx"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: backfilled
---

# fix(ios): stop repeated re-auth on iOS — only latch definitive refresh rejections

[#5553](https://github.com/macro-inc/macro/pull/5553), merged 2026-08-11.

## Symptom

iOS users were repeatedly bounced to the login screen despite having a live session. Investigation traced one possible cause of this to a refresh-failure latch introduced in #5143:

1. **The latch remembered transient failures as "logged out".** Any `/jwt/refresh` failure — proxy 400s, 5xx, offline blips — latched permanently, and `fetchWithToken` additionally converted transient `HTTP_ERROR`s into `UNAUTHORIZED`. On native the webview lives for days without a reload, so one bad response turned into a forced re-login.
2. **A latched `UNAUTHORIZED` destroyed the session without consulting the server.** The base-path redirect called `clearLocalAuthSession()` on any `UNAUTHORIZED`, including one served from the stale latch.
3. **Login flows reset token state too early.** `unsetTokenPromise()` ran before `sessionLogin` resolved, opening a window where a visibility-triggered refresh could re-latch under the new session.
4. **Cold launches misread `navigator.onLine`.** When woken by a notification tap, the webview can report offline while the network is fine; the paused user-info query rendered as "unauthenticated" at the base path → login screen.

## Root cause

_not recorded_

## Fix

**`fetchWithToken.ts`** — only *definitive* rejections latch: a 401 from the refresh endpoint, or a 400 whose body is one of the auth service's known "session cannot be refreshed" messages. Everything else surfaces as `HTTP_ERROR` (no more transient→`UNAUTHORIZED` conversion). The latch now expires after 60s and clears on `online`/visibility-gain events. New `confirmSessionExpired()` bypasses the latch and asks the server directly.

**`Root.tsx`** — before destroying local session state, `SessionExpiredRedirect` confirms the rejection with a fresh server round-trip; if the session is alive it refetches user-info and only treats a repeat 401 as real. `BasePathComponent` treats a paused query as "unknown" rather than "unauthenticated".

**Login flows** (`Login.tsx`, `useSsoLogin.ts`, `sso.ts`) — token state resets only after `sessionLogin` succeeds, closing the re-latch window.

**`user-info.ts`** — the auth check uses `networkMode: 'always'` so a lying `navigator.onLine` can never pause it into a false "unauthenticated".

**`user.ts`** — `isAuthenticated()` is now data-first (extracted as pure `deriveIsAuthenticated()`): a definitive 401 always wins, but retained data survives a failed background refetch. Without this, `networkMode: 'always'` would have regressed *genuinely offline* native cold starts — the failed mount refetch flips the query to error state while keeping restored cache data, and the old error-first ordering dropped all auth-gated chrome. This ordering is also what offline-web local-first will need.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/context/user.test.ts`
- `apps/web/src/lib/core/util/fetchWithToken.spec.ts`
- `apps/web/src/lib/queries/persistence.test.ts`
- `apps/web/src/routes/BasePath.test.tsx`

## Prior art

_not recorded_
