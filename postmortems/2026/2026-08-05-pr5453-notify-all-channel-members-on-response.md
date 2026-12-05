---
pr: 5453
title: "fix(channel_bot): notify all channel members on response"
date: 2026-08-05
area: "channel_bot"
crates:
  - "channels"
paths:
  - "crates/channels/src/domain/models.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
severity: user-facing
source: enriched
---

# fix(channel_bot): notify all channel members on response

[#5453](https://github.com/macro-inc/macro/pull/5453), merged 2026-08-05.

## Symptom

A response edited and sent as a new channel message failed to reach members outside the thread.

## Root cause

The message patch path in `channels/src/domain/service.rs` resolved thread broadcast recipients before applying the post-style notification policy.

## Fix

Resolve recipients from the channel notification participants in the notify-as-posted branch. Send the update with the posted notification context.

## How it was found

_not recorded_

## Prevention

`crates/channels/src/domain/service/test.rs` adds `patch_message_notify_as_posted_broadcasts_to_channel_and_adds_notification_context`.

## Prior art

None found.
