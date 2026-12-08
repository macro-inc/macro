---
pr: 1556
title: "fix streams with new redis, stream debugger, better queries"
date: 2026-02-18
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-chat/component/Chat.tsx"
  - "js/app/packages/core/component/AI/component/debug/Component.tsx"
  - "js/app/packages/core/component/AI/context/ChatContext.tsx"
  - "rust/cloud-storage/stream/src/domain/ext.rs"
  - "rust/cloud-storage/stream/src/domain/types.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/queries/mod.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/queries/test.rs"
  - "rust/cloud-storage/stream/src/outbound/redis_pg/repo.rs"
severity: user-facing
source: enriched
---

# fix streams with new redis, stream debugger, better queries

[#1556](https://github.com/macro-inc/macro/pull/1556), merged 2026-02-18.

## Symptom

A chat could discard a completed stream before its message appeared in the chat history.

## Root cause

`ChatProvider` in `ChatContext.tsx` skipped every stream with `isDone()`, even when it was a new stream ID. The active-stream query helpers also accepted the entity ID and key as independent strings.

## Fix

`ChatProvider` uses the current stream ID to identify duplicate completed streams, while still filtering ID-less streams and streams already present as messages. The Redis/Postgres query helpers derive both lookup fields from `StreamId`, and `Chat.tsx` adds a development-only panel for inspecting active streams.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/stream/src/outbound/redis_pg/queries/test.rs` updates active-stream insert and delete coverage to use `StreamId` and assert its serialized key.

## Prior art

- [#1542](https://github.com/macro-inc/macro/pull/1542): Earlier stream close and active-stream lookup changes touched the same repository code.
