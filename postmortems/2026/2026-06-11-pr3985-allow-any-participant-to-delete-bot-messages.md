---
pr: 3985
title: "fix(channels): allow any participant to delete bot messages"
date: 2026-06-11
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/create-channel-hotkeys.ts"
  - "js/app/packages/channel/Channel/create-channel-message-actions.ts"
  - "js/app/packages/channel/Thread/create-thread-hotkeys.ts"
  - "js/app/packages/channel/Thread/tests/message-actions.test.ts"
  - "js/app/packages/channel/Thread/utils/index.ts"
  - "js/app/packages/channel/Thread/utils/message-actions.ts"
  - "rust/cloud-storage/.sqlx/query-1d06080a159da4e120eefc7c7579fdcf0a2d85ec3fcd3365aabf71a439ad218f.json"
  - "rust/cloud-storage/channel_bots/src/domain/service.rs"
  - "rust/cloud-storage/channel_bots/src/domain/service/tests.rs"
  - "rust/cloud-storage/channels/src/domain/ports.rs"
  - "rust/cloud-storage/channels/src/domain/service.rs"
  - "rust/cloud-storage/channels/src/domain/service/test.rs"
  - "rust/cloud-storage/channels/src/outbound/pg_channels_repo.rs"
severity: user-facing
source: enriched
---

# fix(channels): allow any participant to delete bot messages

[#3985](https://github.com/macro-inc/macro/pull/3985), merged 2026-06-11.

## Symptom

Channel participants could not delete a bot-authored message. Deleting a thinking
placeholder during generation also did not reliably keep the bot response out of the
thread.

## Root cause

The channel service and UI used ownership checks that excluded bot-authored messages
from participant deletion. The bot's final update path still resolved owners of
soft-deleted messages.

## Fix

`rust/cloud-storage/channels/src/domain/service.rs` allows participants to delete bot
messages. Channel and thread action and hotkey helpers in `js/app/packages/channel/`
separate delete eligibility from edit eligibility. The channel owner lookup ignores
deleted messages and `rust/cloud-storage/channel_bots/src/domain/service.rs` drops the
response when the placeholder is gone.

## How it was found

_not recorded_

## Prevention

`js/app/packages/channel/Thread/tests/message-actions.test.ts` covers bot message action
eligibility. The diff also updates
`rust/cloud-storage/channels/src/domain/service/test.rs` and
`rust/cloud-storage/channel_bots/src/domain/service/tests.rs` for the server behavior.

## Prior art

None found.
