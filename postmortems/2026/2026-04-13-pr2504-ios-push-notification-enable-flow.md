---
pr: 2504
title: "fix[ios]: push notification enable flow"
date: 2026-04-13
area: "unknown"
crates: []
paths:
  - "js/app/packages/tauri/src/PushNotification.tsx"
severity: user-facing
source: enriched
---

# fix[ios]: push notification enable flow

[#2504](https://github.com/macro-inc/macro/pull/2504), merged 2026-04-13.

## Symptom

Enabling iOS push notifications could require more than one click.

## Root cause

`usePushNotifications` depended on permission and token resources updating before the server-registration refetch could use the new token.

## Fix

In `PushNotification.tsx`, register the newly returned token with the notification service directly in the enable flow. Clear persisted state when permission or the token is missing and explicitly re-register rotated tokens on launch.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1898](https://github.com/macro-inc/macro/pull/1898): Addressed APNS token refresh in the same lifecycle.
