---
pr: 5880
title: "fix(email): preserve the split layout across Gmail consent"
date: 2026-08-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/lib/constants/routerBase.ts"
  - "apps/web/src/lib/core/constant/SettingsState.tsx"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/core/email-link/return-layout.test.ts"
  - "apps/web/src/lib/core/email-link/return-layout.ts"
severity: user-facing
source: backfilled
---

# fix(email): preserve the split layout across Gmail consent

[#5880](https://github.com/macro-inc/macro/pull/5880), merged 2026-08-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Gmail consent round trip is a full page navigation, and the split layout lives only in the URL — so the callback had nothing to rebuild from and hard-navigated everyone to a mail plus settings layout, throwing away whatever they had open. The flow now stashes its layout URL (and `settingsReturnTo`) against the link id init mints and restores it on return; with nothing to restore the callback lands on the default route with Connections docked instead of picking mail over calendar.

Verified against dev by starting the real flow from the calendar toast and from Settings, stopping at Google's consent screen, and replaying the redirect back: a calendar/files/agents layout comes back intact, solo settings comes back with "Back to app" still pointing at the layout behind it, and `?preview=0` survives.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/email-link/return-layout.test.ts`

## Prior art

_not recorded_
