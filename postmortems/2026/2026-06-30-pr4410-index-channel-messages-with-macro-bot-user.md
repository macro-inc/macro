---
pr: 4410
title: "fix(search): index channel messages with Macro-bot user mentions"
date: 2026-06-30
area: "search"
crates: []
paths:
  - ".github/workspace-dep-closures.json"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/mention_utils/Cargo.toml"
  - "rust/cloud-storage/mention_utils/src/parse.rs"
  - "rust/cloud-storage/mention_utils/src/tests.rs"
  - "rust/cloud-storage/search_processing_service/src/process/channel.rs"
severity: user-facing
source: backfilled
---

# fix(search): index channel messages with Macro-bot user mentions

[#4410](https://github.com/macro-inc/macro/pull/4410), merged 2026-06-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Channel messages containing a Macro-bot user mention failed to index (DLQ, never searchable): the mention `userId` is a bare bot UUID, which `BorrowedUserIdStr` rejected, failing the whole message parse. Adds `BorrowedPrincipal` (User|Bot) in `macro_user_id` so a mention id resolves to a bot via the `bot_id` crate (accepts both `bot|<uuid>` and the bare UUID already in stored content), and makes `process_channel_message_update` log + index raw content on a parse error instead of erroring the pipeline.

Existing affected messages are already DLQ'd — after deploy they need a channel reindex (`POST /internal/backfill/channels` on search_processing_service) to become searchable.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/mention_utils/src/tests.rs`

## Prior art

_not recorded_
