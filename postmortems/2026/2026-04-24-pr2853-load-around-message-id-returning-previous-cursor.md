---
pr: 2853
title: "fix(channels): load_around_message_id returning previous_cursor when it shouldn't"
date: 2026-04-24
area: "channels"
crates: []
paths:
  - "js/app/packages/queries/channel/channel-messages.ts"
  - "rust/cloud-storage/channels/src/domain/ports.rs"
  - "rust/cloud-storage/channels/src/domain/service.rs"
  - "rust/cloud-storage/channels/src/domain/service/test.rs"
  - "rust/cloud-storage/channels/src/inbound/axum_router.rs"
  - "rust/cloud-storage/channels/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(channels): load_around_message_id returning previous_cursor when it shouldn't

[#2853](https://github.com/macro-inc/macro/pull/2853), merged 2026-04-24.

## Symptom

Newly sent channel messages could fail to appear live after opening the channel around a message near the newest end.

## Root cause

The around-message response supplied a `previous_cursor` even when no newer messages existed. `channel-messages.ts` treated that cursor as evidence that the newest page was absent.

## Fix

`channels/src/domain/service.rs` returns the centered page with `has_more_newer`. `channels/src/inbound/axum_router.rs` uses that flag to emit a previous cursor only when newer rows exist.

## How it was found

_not recorded_

## Prevention

`channels/src/domain/service/test.rs` checks `has_more_newer` for centered windows near both edges and in small channels. `channels/src/inbound/axum_router/test.rs` updates coverage for the resulting cursors.

## Prior art

- [#2814](https://github.com/macro-inc/macro/pull/2814): Added the guard against inserting live messages into a page that does not reach the newest edge.
- [#1627](https://github.com/macro-inc/macro/pull/1627): Earlier fix for the previous cursor on around-message loads.
