---
pr: 2707
title: "fix(channel): mark message notification viewed when it arrives after mount"
date: 2026-04-21
area: "channel"
crates: []
paths:
  - "js/app/packages/notifications/components/MarkMessageNotifications.tsx"
severity: user-facing
source: enriched
---

# fix(channel): mark message notification viewed when it arrives after mount

[#2707](https://github.com/macro-inc/macro/pull/2707), merged 2026-04-21.

## Symptom

Opening a channel after a cold start could leave its unread badge visible when the notification arrived through pagination after mount.

## Root cause

In `js/app/packages/notifications/components/MarkMessageNotifications.tsx`, the mount-only cache lookup fell back to a websocket subscription that did not observe query results.

## Fix

Use a reactive effect over the notifications memo. Mark the matching unseen notification when it becomes available and guard against repeated writes.

## How it was found

The PR body records a cold-start reproduction involving a message received while the app was closed.

## Prevention

No new regression test added.

## Prior art

- [#2482](https://github.com/macro-inc/macro/pull/2482): previously fixed channel message notification read status.
