---
pr: 11413
title: "fix(search): end a channel message event as source_missing when its channel is gone"
date: 2026-11-19
area: "search"
crates:
  - "comms_db_client"
  - "search_processing_service"
paths:
  - "crates/comms_db_client/src/channels/channel_exists.rs"
  - "crates/comms_db_client/src/channels/mod.rs"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/attempts.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/attempts/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/message.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/src/process/channel.rs"
  - "services/search_processing_service/src/process/channel/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): end a channel message event as source_missing when its channel is gone

[#11413](https://github.com/macro-inc/macro/pull/11413), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When a channel is deleted with its messages before the indexer reads their `message.posted` events, the indexer now checks the channel, finds it gone, and ends the event as `source_missing` on its first attempt instead of failing it three times and queueing a replay; the channel's delete event already removes the channel's message documents, which carry the channel id as `entity_id`, and a missing message in a channel that still exists is still retried. In production these were 550 dropped events between 9 and 18 Nov, and a read-only lookup of 19 sampled drops found each channel, and every message in it, gone. The `source_missing` outcome comes from #11389, now on main. The new existence check is a primary-key probe that runs only when a message row is missing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
