---
pr: 7845
title: "fix(ios): restore push notification reply navigation"
date: 2026-10-09
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/lib/tauri/PushNotification.test.tsx"
  - "apps/web/src/lib/tauri/PushNotification.tsx"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tests/native/ios/README.md"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(ios): restore push notification reply navigation

[#7845](https://github.com/macro-inc/macro/pull/7845), merged 2026-10-09.

## Symptom

Tapping an iOS thread-reply push could open the app without revealing the reply.

## Root cause

The local-notification plugin replaced the push plugin's native notification delegate and ignored remote taps. The frontend also gated tap handling on successful APNs registration.

## Fix

Initialize the push plugin last in the iOS Tauri builder and attach the tap listener independently of registration in `PushNotification.tsx`. Buffered responses can then navigate to the reply while registration is pending or failed.

## How it was found

_not recorded_

## Prevention

Document simulator checks for foreground, background and terminated states in `apps/web/tests/native/ios/README.md`. Remove the old `PushNotification.test.tsx` suite.

## Prior art

None found.
