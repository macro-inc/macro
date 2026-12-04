---
pr: 9220
title: "fix(messages): send messages that mention items the sender cannot view"
date: 2026-10-30
area: "messages"
crates:
  - "channels"
  - "messages"
paths:
  - "crates/channels/src/inbound/toolset/send_channel_message.rs"
  - "crates/messages/src/domain/service.rs"
  - "crates/messages/src/domain/service/test.rs"
  - "crates/messages/src/domain/service/test/event_posts.rs"
severity: user-facing
source: backfilled
---

# fix(messages): send messages that mention items the sender cannot view

[#9220](https://github.com/macro-inc/macro/pull/9220), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

If a message mentioned something the sender could not view, such as a channel they are not a member of, `MessageService::validate_references` rejected the whole message as `Forbidden`, so it failed to send. Mentions copied from elsewhere, like an AI chat reply, hit this easily.

## Fix

- A mention of an item the sender cannot view stays in the content but is not recorded. It shares, notifies, and triggers nothing; recipients see the chip only if they have their own access.
- Attachments the sender cannot view are still rejected.
- The `SendChannelMessage` tool's `Forbidden` text no longer mentions mentions.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
