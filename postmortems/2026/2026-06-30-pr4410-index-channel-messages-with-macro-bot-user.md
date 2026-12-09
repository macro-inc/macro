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
source: enriched
---

# fix(search): index channel messages with Macro-bot user mentions

[#4410](https://github.com/macro-inc/macro/pull/4410), merged 2026-06-30.

## Symptom

Channel messages containing a bot mention failed indexing and were missing from search.

## Root cause

`ParsedUserMention` in `mention_utils/src/parse.rs` tried to decode the bot identifier as a branded user ID. `process_channel_message_update` propagated the parse error.

## Fix

`mention_utils` stores mention IDs as strings and formats mentions with the supplied display field. The channel processor logs parsing failures and indexes raw content so one invalid mention does not drop the message.

## How it was found

The PR body records affected messages in the indexing dead-letter queue.

## Prevention

`rust/cloud-storage/mention_utils/src/tests.rs` adds bot mention coverage and updates user mention assertions for the string ID.

## Prior art

None found.
