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
source: backfilled
---

# fix(ai): teach prompt to link channel messages

[#4124](https://github.com/macro-inc/macro/pull/4124), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- add the native channel-message mention format to the shared AI mention prompt
- tell the model to prefer specific message links when tools return both channel and message ids
- add prompt composition coverage for the channel_message_id instruction

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/prompt/tests/compose.rs`

## Prior art

_not recorded_
