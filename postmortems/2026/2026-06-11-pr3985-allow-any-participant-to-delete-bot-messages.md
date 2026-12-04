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
source: backfilled
---

# fix(channels): allow any participant to delete bot messages

[#3985](https://github.com/macro-inc/macro/pull/3985), merged 2026-06-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Backend: `delete_message` now authorizes deletion when the message owner is a bot, so any channel participant can delete bot-authored messages. Editing remains restricted to the author and admins/owners.
- Frontend: split `canEditOrDeleteMessage` into `canEditMessage`/`canDeleteMessage` so the delete action (menu + backspace hotkey, channel and thread views) is offered on bot messages while edit stays author-only.
- If a participant deletes the bot's "thinking" placeholder while the agent is running, the bot now drops its response instead of silently rewriting the deleted message (`get_message_owner` excludes soft-deleted rows, and the bot treats `NotFound` on the final patch as "no response wanted").

https://claude.ai/code/session_01MQunuuSKkc4rqUASHYBvHZ

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/channel/Thread/tests/message-actions.test.ts`
- `rust/cloud-storage/channel_bots/src/domain/service/tests.rs`

## Prior art

_not recorded_
