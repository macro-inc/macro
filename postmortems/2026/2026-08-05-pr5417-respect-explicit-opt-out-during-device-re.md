---
pr: 5417
title: "fix(push): respect explicit opt-out during device re-registration sync"
date: 2026-08-05
area: "push"
crates:
  - "web"
paths:
  - "apps/web/src/lib/tauri/PushNotification.tsx"
severity: user-facing
source: enriched
---

# fix(push): respect explicit opt-out during device re-registration sync

[#5417](https://github.com/macro-inc/macro/pull/5417), merged 2026-08-05.

## Symptom

Push notifications could resume after a user disabled them in the iOS app.

## Root cause

`syncDeviceRegistration` re-registered on launch or login when OS permission was granted. It had no persisted check for a separate in-app opt-out.

## Fix

`PushNotification.tsx` persists an explicit opt-out and checks it before automatic re-registration. Login and logout registration state is tracked separately.

## How it was found

A user reported that push resumed after an explicit in-app opt-out.

## Prevention

No new regression test added.

## Prior art

- [#5348](https://github.com/macro-inc/macro/pull/5348): Changed launch and login registration to avoid sending pushes to the previous account.
