---
pr: 8880
title: "fix(calls): allow native Android call pushes to publish to FCM"
date: 2026-10-27
area: "calls"
crates: []
paths:
  - "docs/development/android.md"
  - "infra/packages/shared/src/macro_notify.ts"
  - "infra/stacks/cloud-storage-service/index.ts"
severity: internal
source: backfilled
---

# fix(calls): allow native Android call pushes to publish to FCM

[#8880](https://github.com/macro-inc/macro/pull/8880), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Native Android calls never ring. Every native Android call push in prod fails at SNS before it reaches FCM:

```
AuthorizationErrorException: … cloud-storage-service-role-prod … is not authorized
to perform: SNS:Publish on resource: …:app/GCM/notification-fcm-platform-prod
```

In Datadog, all 11 `send_voip_push` spans to Android (GCM) endpoints over the last 14 days failed this way. Every iOS VoIP publish from the same code succeeded. The document storage service publishes call pushes itself (#7294), but its SNS policy only lists the APNS VoIP platform application. So the phone never gets the call push and there is no lock-screen call screen. The call falls back to the ordinary "Incoming Call in #…" alert.

## Fix

- `infra/packages/shared/src/macro_notify.ts`: `getMacroNotify()` also returns the FCM platform application ARN. It is selected from the notification stack's existing `notificationSnsPlatformArns` output, and resolution fails loudly if no GCM application is listed.
- `infra/stacks/cloud-storage-service/index.ts`: the task role's SNS policy covers the FCM application alongside APNS VoIP.
- `docs/development/android.md`: notes that native calls need this grant, and what failure looks like without it.

I rejected adding a dedicated `notificationFcmPlatformArn` output. `deploy_all_services.yml` deploys stacks in a parallel matrix, so cloud-storage-service could read the new output before the notification stack publishes it, and `requireOutput` would fail. That would happen on the first dev push and again on the prod release. `notificationSnsPlatformArns` has been exported since 2025.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
