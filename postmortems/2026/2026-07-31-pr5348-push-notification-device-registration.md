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
source: enriched
---

# fix(ios): push notification device registration

[#5348](https://github.com/macro-inc/macro/pull/5348), merged 2026-07-31.

## Symptom

An iOS device that switched accounts could still receive pushes for the previous account. A startup network failure could also incorrectly make push permission appear denied.

## Root cause

Registration rows remained associated with the old user because logout did not unregister and login did not re-register. Startup refreshed only rotated tokens and could conflate registration failure with permission denial.

## Fix

Add a push registration lifecycle that synchronizes current APNs and VoIP tokens on login or startup and unregisters them on logout. Clear persisted and delivered push state on logout, enforce one owner per token on the backend and keep permission state independent of registration failures.

## How it was found

_not recorded_

## Prevention

Update registration coverage in `crates/notification/src/domain/service/device/test.rs` and push and VoIP fixtures in the corresponding service test modules.

## Prior art

None found.
