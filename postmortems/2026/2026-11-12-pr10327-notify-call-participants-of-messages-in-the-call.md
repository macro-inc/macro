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
source: enriched
---

# fix(calls): notify call participants of messages in the call chat

[#10327](https://github.com/macro-inc/macro/pull/10327), merged 2026-11-12.

## Symptom

Messages in a channel call's chat did not notify other people on the call.

## Root cause

The channel's thread audience excluded active callers, who had typically not followed the thread yet.

## Fix

Include active callers who are channel members in the thread audience in `channels/src/domain/side_effects.rs`. Use that audience for reply and mention notifications while excluding nonmember guests.

## How it was found

_not recorded_

## Prevention

`crates/channels/src/domain/side_effects/test.rs` checks replies and mentions to participants connected to the thread's call.

## Prior art

None found.
