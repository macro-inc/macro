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
source: backfilled
---

# fix(channels): load_around_message_id returning previous_cursor when it shouldn't

[#2853](https://github.com/macro-inc/macro/pull/2853), merged 2026-04-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When receiving a new channel message through `connection_gateway` we optimistically insert the newest message into the channel-messages query data in the last page.

Before this pr (https://github.com/macro-inc/macro/commit/aadb4de8badd91d93809fd991aac6a801b116d9d), there was an issue when optimistically inserting new incoming messages, even when we didn't have the last page loaded. 
To fix this I added a check to ensure that we only optimistically insert new messages when the `previous_page` is undefined, meaning that we have the "newest message".

However, this fix was breaking live updating for your own sent messages when you loaded a channel using `load_around_message_id`, because `load_around` was not providing the correct `previous_cursor`. It was returning a `previous_cursor` even when there where no newer messages below.

This pr fixes that.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
