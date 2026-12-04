---
pr: 5348
title: "fix(ios): push notification device registration"
date: 2026-07-31
area: "ios"
crates:
  - "notification"
  - "web"
paths:
  - ".sqlx/query-78f1cf9da464937604c1a2d5115c014cab9de72bd88605ff47a316baa2c7acc2.json"
  - ".sqlx/query-a89be8ead6a9c4614b738c82ffeb34fcad4e23fe3f2c30a6223d0fc05d2fe22f.json"
  - ".sqlx/query-c30215af0b9eed6ebb9aee2ab60c847dc1766df4e5280c91067a1ce92c9f40d5.json"
  - ".sqlx/query-dc14a4d8f89e55287b4dccb4422e52fa08b7bc0e4836b505315b03c633bc3381.json"
  - "apps/web/src/features/channel/Call/use-callkit.ts"
  - "apps/web/src/lib/core/auth/logout.ts"
  - "apps/web/src/lib/core/auth/push-registration-lifecycle.ts"
  - "apps/web/src/lib/queries/auth/user-info.ts"
  - "apps/web/src/lib/tauri/PushNotification.tsx"
  - "crates/notification/src/domain/ports.rs"
  - "crates/notification/src/domain/service/device/test.rs"
  - "crates/notification/src/domain/service/ingress.rs"
  - "crates/notification/src/domain/service/push_notification_event/test.rs"
  - "crates/notification/src/domain/service/test.rs"
  - "crates/notification/src/domain/service/voip/test.rs"
  - "crates/notification/src/inbound/http/device.rs"
  - "crates/notification/src/inbound/http/test.rs"
  - "crates/notification/src/outbound/device_registration.rs"
  - "crates/notification/src/outbound/repository.rs"
  - "tooling/notification_sandbox/src/adapters/sandbox_repository.rs"
severity: user-facing
source: backfilled
---

# fix(ios): push notification device registration

[#5348](https://github.com/macro-inc/macro/pull/5348), merged 2026-07-31.

## Symptom

A device that switched from Account A to Account B kept receiving A's push notifications. The backend maps `user_id → device_token` and fans out to every row for a user. Nothing removed that row on an account switch: logout never called `/device/unregister`, login never called `/device/register`, the launch-time sync only re-registered when the APNs token rotated, and the permission prompt that would have triggered a fresh registration was suppressed by persisted state.

## Root cause

_not recorded_

## Fix

Every login and every app launch with an existing session now re-registers the device's tokens under the current user. Registration is idempotent on `user_id`, so this also retroactively heals stale rows in production on first launch after ship.

Logout now unregisters, clears persisted push-registration state, and clears the user's delivered notifications from iOS Notification Center.

On the backend, registration now enforces "one registration per physical token."

Additional bug fixed where persisted client push state could flip off on a network blip at cold start no longer flips push to "denied" in Settings or breaks notification dedupe.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
