---
pr: 1898
title: "fix[mobile]: refresh apns token if needed"
date: 2026-03-11
area: "unknown"
crates: []
paths:
  - "js/app/packages/tauri/src/PushNotification.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: refresh apns token if needed

[#1898](https://github.com/macro-inc/macro/pull/1898), merged 2026-03-11.

## Symptom

An iOS device could stop receiving push notifications after its APNs token rotated.

## Root cause

The launch flow in `PushNotification.tsx` reused its stored registration result without checking for a rotated token.

## Fix

After notification permission settles, ask iOS for a fresh registration if permission is granted and a token is stored. On rotation, best-effort unregister the old token and update the registration result so the existing resource sends the new token.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
