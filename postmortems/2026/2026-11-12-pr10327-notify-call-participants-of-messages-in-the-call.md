---
pr: 10327
title: "fix(calls): notify call participants of messages in the call chat"
date: 2026-11-12
area: "calls"
crates:
  - "channels"
paths:
  - "crates/channels/src/domain/side_effects.rs"
  - "crates/channels/src/domain/side_effects/test.rs"
  - "docs/agent-guide/calls.md"
  - "docs/design/call-chat-in-channel.md"
severity: user-facing
source: backfilled
---

# fix(calls): notify call participants of messages in the call chat

[#10327](https://github.com/macro-inc/macro/pull/10327), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A channel call's chat is a thread in the channel. People connected to the call were removed from that thread's notifications, and they rarely follow the thread before they post in it. As a result, a message sent in the call chat produced no pop-up for anyone else on the call.

## Fix

- Channel members connected to the call now join the thread's audience for reply, user-mention and document-mention notifications, as if they followed the thread.
- People connected to the call who aren't channel members (guests) are still excluded.
- The calls agent guide and the call-chat design doc describe the new rule.

Chat on meeting calls that aren't in a channel (`call` parent discussions) still sends no notifications. That's a separate path in `messages::DiscussionDelivery`, and this change doesn't touch it.

MACRO-01a1cbd5-ecb6-7024-a1db-51e9e78beb5b

Macro agent session: https://macro.com/app/agent/6bc6ceed-9bd1-5cf4-a7fd-c31ba5643ca5

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
