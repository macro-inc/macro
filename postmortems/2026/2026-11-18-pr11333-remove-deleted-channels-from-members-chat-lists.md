---
pr: 11333
title: "fix(channels): remove deleted channels from members' Chat lists"
date: 2026-11-18
area: "channels"
crates:
  - "channels"
  - "sdk"
  - "search_processing_service"
  - "soup_realtime"
  - "web"
  - "webhook"
paths:
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/domain/broker_events.rs"
  - "crates/channels/src/domain/broker_events/test.rs"
  - "crates/channels/src/domain/events.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test/deletion.rs"
  - "crates/channels/src/domain/side_effects.rs"
  - "crates/soup_realtime/AGENTS.md"
  - "crates/soup_realtime/README.md"
  - "crates/soup_realtime/src/domain/models.rs"
  - "crates/soup_realtime/src/domain/service.rs"
  - "crates/soup_realtime/src/domain/service/test.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test.rs"
  - "crates/webhook/src/domain/ingestion/test.rs"
  - "crates/webhook/src/inbound/kafka_consumer/test.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: backfilled
---

# fix(channels): remove deleted channels from members' Chat lists

[#11333](https://github.com/macro-inc/macro/pull/11333), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

When a channel's owner deleted a channel or group chat, the other members kept it in their open Chat lists until they navigated away or reloaded. The delete removes the channel and its memberships before `channel.deleted` is consumed. `soup_realtime` resolves a patch's recipients from current access, so the `Deleted` patch went to no one. The server read was already correct: after a reload the channel is gone. The web cache was too: given the patch, it drops the row at once at every width.

## Fix

`channel.deleted` now carries `participant_user_ids`, the active members read before the delete. `delete_channel` already loaded them for its owner check, so this adds no query. `soup_realtime` sends the channel's `Deleted` patch to those users as well as to any current accessors, deduplicated (`SoupRealtimePatch::with_named_recipients`). Other patches keep their current-access recipients.

The storage OpenAPI spec and the generated SDK types carry the new optional field.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
