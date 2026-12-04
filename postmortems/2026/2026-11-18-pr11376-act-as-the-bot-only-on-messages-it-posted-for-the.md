---
pr: 11376
title: "fix(messages): act as the bot only on messages it posted for the caller"
date: 2026-11-18
area: "messages"
crates:
  - "channels"
  - "messages"
paths:
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/inbound/toolset.rs"
  - "crates/channels/src/inbound/toolset/test.rs"
  - "crates/messages/AGENTS.md"
  - "crates/messages/src/domain/models.rs"
  - "crates/messages/src/inbound/toolset.rs"
  - "crates/messages/src/inbound/toolset/test.rs"
severity: user-facing
source: enriched
---

# fix(messages): act as the bot only on messages it posted for the caller

[#11376](https://github.com/macro-inc/macro/pull/11376), merged 2026-11-18.

## Symptom

Agent tools could apply a bot's edit or delete authority to a message posted for another user.

## Root cause

The channel and comment toolsets checked that the bot was the sender without checking the attributed requesting user.

## Fix

Use `Message::posted_by_bot_for` to require matching sender and requester before using the bot's authority. Otherwise apply the caller's ordinary edit, delete and moderation rules.

## How it was found

_not recorded_

## Prevention

Add authorization cases in `crates/channels/src/inbound/toolset/test.rs` and `crates/messages/src/inbound/toolset/test.rs`.

## Prior art

None found.
