---
pr: 9248
title: "fix(auth): reload native sign-out onto the login screen"
date: 2026-11-02
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/auth/logout.test.ts"
  - "apps/web/src/lib/core/auth/logout.ts"
  - "docs/agent-guide/login.md"
severity: user-facing
source: enriched
---

# fix(auth): reload native sign-out onto the login screen

[#9248](https://github.com/macro-inc/macro/pull/9248), merged 2026-11-02.

## Symptom

Signing out of a native app could leave it on an endless loading screen instead of Login.

## Root cause

`useLogout` called router navigation just before reloading. The router committed its URL after a transition, which could finish after the webview had reloaded the old signed-in route.

## Fix

`logout.ts` uses `history.replaceState` to write `#/login` synchronously. The subsequent native reload starts on the sign-in screen.

## How it was found

Sign-out and startup telemetry showed the reloaded route was often outside Login on iOS, Android, and macOS.

## Prevention

`apps/web/src/lib/core/auth/logout.test.ts` checks that auth clears and the location is Login when reload runs.

## Prior art

None found.
