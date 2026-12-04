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
source: enriched
---

# fix(desktop): name the channel in macOS message notifications again

[#12182](https://github.com/macro-inc/macro/pull/12182), merged 2026-11-25.

## Symptom

Signed macOS notifications for channel messages and document comments showed only the sender.

## Root cause

The communication intent carried a group name but no recipients, so macOS presented it as a direct conversation.

## Fix

In `communication.rs`, give notifications with a group name two opaque stand-in recipients. macOS can then display the channel or document name.

## How it was found

_not recorded_

## Prevention

Cover notification formatting in `notification-platform.test.ts`, `macos_notification_permission/communication/test.rs`, and `channel_push/test.rs`.

## Prior art

- [#8566](https://github.com/macro-inc/macro/pull/8566): introduced macOS communication notification intents.
