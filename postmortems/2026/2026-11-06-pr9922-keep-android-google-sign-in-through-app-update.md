---
pr: 9922
title: "fix(auth): keep Android Google sign-in through app update reloads"
date: 2026-11-06
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/auth/useSsoLogin.test.ts"
  - "apps/web/src/features/auth/useSsoLogin.ts"
  - "apps/web/tauri/src-tauri/README.md"
  - "docs/agent-guide/login.md"
severity: user-facing
source: backfilled
---

# fix(auth): keep Android Google sign-in through app update reloads

[#9922](https://github.com/macro-inc/macro/pull/9922), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

On Android, the first **Continue with Google** after installing the app can
complete Google sign-in, create the account, and still drop the user back on
**Login**. Tapping again signs straight in, because the browser already holds
the Google session.

Over-the-air (OTA) bundle reloads cause this. A fresh install starts on the
web bundle embedded in the Play binary while the updater downloads a newer
one. Opening the Auth Tab hides the page, and returning foregrounds it. Both
are moments when a finished bundle applies and reloads the webview. A reload
in either of two windows loses the sign-in:

- **While the sheet is open:** the session code comes back to a document that
  no longer exists.
- **After the code is redeemed:** the native path writes the login hint
  (`macro:login`) only once the identity refetch resolves. A document that
  loads without the hint never checks identity (`shouldQueryUserInfo` starts
  false), so `/` routes to `/welcome` and then `/login`, over valid cookies in
  the native jar.

PostHog shows the second window directly. On Android, a `login` event was
followed by a same-process `native_webview_started` reload onto `#/login`,
with an unidentified document, 7 times across two days. In one full
sequence, the reload landed 6 seconds after the sheet opened, the backend
recorded the new account 18 seconds later, and the next tap reached Home in
8 seconds.

#9273 added `holdAutomaticReload` for the sheet. The hold is released in
`authenticate`'s `finally`, before `sessionLogin` runs, so the redemption
window stays open.

Task: https://macro.com/app/task/01a1ae0e-2052-7e68-9e71-4924f498df18

## Fix

```
before: hold [── sheet ──] release ─ redeem ─ refetch identity ─ write hint
                                   └──────── reload here: /login ────────┘
after:  hold [── sheet ── redeem ─ write hint ─ refetch identity ─ email init] release
```

A reload after the hint is down probes identity and lands in the app, so the
hint is written as soon as the session cookies exist. The same rule already
applies to the hosted web SSO redirect (#8604).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/useSsoLogin.test.ts`

## Prior art

_not recorded_
