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
source: backfilled
---

# fix(auth): reload native sign-out onto the login screen

[#9248](https://github.com/macro-inc/macro/pull/9248), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Signing out of the desktop, iOS and Android apps could leave the app on an
endless loading screen instead of the sign-in screen. The webview reloaded
the route it signed out from. With the session gone, that route's
account data is never requested, so its views stay on loading placeholders
with only the signed-out "Create an account" banner on screen.

Telemetry over the last two weeks (`native_webview_started` following
`sign_out` on the same device): the reloaded document started somewhere
other than `#/login` in 22 of 22 iOS sign-outs, 3 of 3 Android and 4 of 6 Mac
desktop. Several desktop users had to press Sign out a second time.

## Fix

`useLogout` called the router's `navigate('/login')` and then
`reloadApp('logout')`. Solid Router writes a navigation's URL only once its
`startTransition` settles, and `reloadApp` calls `location.reload()` after at
most 250 ms. So the reload restarted the old hash route:

```
before:  navigate('/login') ──▶ transition pending ──▶ reload()  ──▶ #/home (signed out, loading forever)
                                       └─ URL written to #/login after reload() already started

after:   history.replaceState(#/login) ──▶ reload() ──▶ #/login (sign-in screen)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/auth/logout.test.ts`

## Prior art

_not recorded_
