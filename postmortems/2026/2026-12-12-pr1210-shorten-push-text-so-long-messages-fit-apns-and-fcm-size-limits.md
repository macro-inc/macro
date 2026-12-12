---
pr: 1210
title: "fix(notifications): shorten push text so long messages fit APNS and FCM size limits"
date: 2026-12-12
area: "notifications"
crates:
  - "notification"
paths:
  - "crates/notifications/notification/core/src/service/egress.rs"
  - "crates/notifications/notification/core/src/service/egress/test.rs"
  - "postmortems/2026/2026-12-12-pr1210-shorten-push-text-so-long-messages-fit-apns-and-fcm-size-limits.md"
severity: user-facing
source: written
---

# fix(notifications): shorten push text so long messages fit APNS and FCM size limits

[#1210](https://github.com/macro-inc/macro-internal/pull/1210).

## Symptom

Long channel messages sent no iOS push at all. APNS refused the payload as too
large, and these refusals were most of the notification service's delivery errors.

## Root cause

The alert body is the full message text with no length cap (`alert_apns` in
`model_notifications`, used by many notification kinds), and egress sent it as
is. APNS refuses payloads over 4096 bytes; FCM has the same limit.

## Fix

Egress (`ios_notification`, `android_notification`) shortens the visible text,
body first and then subtitle and title, on a char boundary with "…", until the
serialized payload is at most 3,900 bytes. The cut counts bytes as JSON escapes
them. Data fields (notification ID, recipient, navigation) are never touched.

## How it was found

Production error logs of the notification service.

## Prevention

Unit tests in the egress test module build 10 KB alerts with multi-byte and
escaped characters and assert the serialized payload fits and keeps its data.

## Prior art

None found: earlier notification postmortems cover device registration,
navigation and APNS environments, not payload size.
