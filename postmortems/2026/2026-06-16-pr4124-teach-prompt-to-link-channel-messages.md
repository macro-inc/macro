---
pr: 4124
title: "fix(ai): teach prompt to link channel messages"
date: 2026-06-16
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/prompt/src/mentions.rs"
  - "rust/cloud-storage/prompt/tests/compose.rs"
severity: user-facing
source: enriched
---

# fix(ai): teach prompt to link channel messages

[#4124](https://github.com/macro-inc/macro/pull/4124), merged 2026-06-16.

## Symptom

AI responses could link to a channel even when the tool result identified a specific message.

## Root cause

The shared instructions in `prompt/src/mentions.rs` documented channel mentions without the message parameter.

## Fix

Add the native channel message mention format with `channel_message_id` in `blockParams`. Instruct the model to use the specific format when the result contains both IDs.

## How it was found

_not recorded_

## Prevention

`prompt/tests/compose.rs` verifies that the base prompt includes the format and channel-only guidance.

## Prior art

None found.
