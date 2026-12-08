---
pr: 1627
title: "fix(channels): make sure load around has previous cursor"
date: 2026-02-22
area: "channels"
crates: []
paths:
  - "rust/cloud-storage/channels/src/inbound/axum_router.rs"
  - "rust/cloud-storage/channels/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(channels): make sure load around has previous cursor

[#1627](https://github.com/macro-inc/macro/pull/1627), merged 2026-02-22.

## Symptom

The channel messages endpoint omitted the previous cursor when loading around a message.

## Root cause

`get_channel_messages_handler` suppressed the previous cursor when `load_around_message_id` was present.

## Fix

The handler in `channels/src/inbound/axum_router.rs` allows a previous cursor for load-around and cursor-based requests. An initial request with neither still suppresses it.

## How it was found

_not recorded_

## Prevention

`messages_around_returns_previous_cursor_when_items_present` in `rust/cloud-storage/channels/src/inbound/axum_router/test.rs` verifies the load-around response.

## Prior art

None found.
