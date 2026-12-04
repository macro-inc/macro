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
source: enriched
---

# fix(messages): send messages that mention items the sender cannot view

[#9220](https://github.com/macro-inc/macro/pull/9220), merged 2026-10-30.

## Symptom

A channel message could fail to send with `Forbidden` when it contained a mention the sender could not view.

## Root cause

`MessageService::validate_references` rejected an inaccessible mention along with inaccessible attachments.

## Fix

`messages/src/domain/service.rs` keeps the mention in the message body but excludes it from recorded references and their side effects. Attachments remain subject to the access check, and `send_channel_message.rs` updates the corresponding tool error.

## How it was found

_not recorded_

## Prevention

`crates/messages/src/domain/service/test.rs` and `test/event_posts.rs` cover inaccessible mentions and message posting behavior.

## Prior art

None found.
