---
pr: 3436
title: "fix(notif): channel reply notif title"
date: 2026-05-26
area: "notif"
crates: []
paths:
  - "rust/cloud-storage/model_notifications/src/metadata.rs"
  - "rust/cloud-storage/model_notifications/src/metadata/test.rs"
severity: user-facing
source: enriched
---

# fix(notif): channel reply notif title

[#3436](https://github.com/macro-inc/macro/pull/3436), merged 2026-05-26.

## Symptom

Channel reply notification titles could show the wrong sender or fail if a sender argument was missing.

## Root cause

`ChannelReplyMetadata::format_title` required the supplied `sender_id` and used its full email string even though reply metadata already held the user ID.

## Fix

`metadata.rs` formats the title from the local part of `self.user_id`. The title no longer depends on an externally supplied sender ID.

## How it was found

_not recorded_

## Prevention

`channel_reply_title_uses_reply_sender_from_metadata` in `model_notifications/src/metadata/test.rs` verifies that reply metadata supplies the title sender.

## Prior art

None found.
