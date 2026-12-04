---
pr: 12182
title: "fix(desktop): name the channel in macOS message notifications again"
date: 2026-11-25
area: "desktop"
crates:
  - "model_notifications"
  - "web"
paths:
  - "apps/web/src/features/notifications/tests/notification-platform.test.ts"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/macos_notification_permission/communication.rs"
  - "apps/web/tauri/src-tauri/src/macos_notification_permission/communication/test.rs"
  - "crates/model_notifications/src/metadata/channel_push/test.rs"
severity: user-facing
source: backfilled
---

# fix(desktop): name the channel in macOS message notifications again

[#12182](https://github.com/macro-inc/macro/pull/12182), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Since #8566, signed macOS desktop builds show a channel message as if it were a direct message. The alert is titled with the sender alone and the channel is dropped. The same happens to every alert from a person that names where it happened, such as a comment on a document.

#8566 presents alerts from people as communication notifications, built from an `INSendMessageIntent`. That intent carried the channel as its speakable group name but had no recipients. macOS names a group conversation only when its message has more than one recipient. With fewer, it shows a one-to-one message: the title becomes the sender, and the subtitle and group name are dropped. Local and ad-hoc builds lack the communication entitlement and still show the plain subtitle, which hid the problem before release.

iOS, Android, browser, Linux, and Windows notifications still name the channel.

## Fix

- `communication.rs`: when the alert has a group name (the subtitle the frontend already sends: a channel, a document, or what a ping is about), the intent gets two opaque stand-in recipients. macOS then presents a group conversation with that name. Direct messages pass no group name and stay one-to-one. Sender-less alerts (reminders) are unchanged. The `INPerson` construction moves into a `person` helper shared by the sender and the stand-ins.
- Tests:
  - `message_intent` (macOS only): a channel alert has two or more recipients, the channel as its group name, and the channel as its conversation; a direct message has neither.
  - The APNs alert title and body, which iOS shows and Android copies: channel message and DM, mention in a channel and in a DM, and reply.
  - `toPlatformNotificationData`: title, body, sender, and conversation for mentions and replies, in channels and in DMs.
- The `src-tauri` README records the recipient requirement.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications/tests/notification-platform.test.ts`

## Prior art

_not recorded_
