---
pr: 4756
title: "fix: broken chat history query"
date: 2026-07-13
area: "repo"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/src/chat_history/mod.rs"
severity: user-facing
source: enriched
---

# fix: broken chat history query

[#4756](https://github.com/macro-inc/macro/pull/4756), merged 2026-07-13.

## Symptom

Chat history queries failed.

## Root cause

The queries in `macro_db_client/src/chat_history/mod.rs` joined `ChatMessageAttachment` and selected message content without converting it to text.

## Fix

Join `ChatAttachment` in both history queries and select `m.content::text` for the message content field. This matches the attachment table and returned content type.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
