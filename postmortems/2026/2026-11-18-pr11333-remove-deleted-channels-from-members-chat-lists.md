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
source: enriched
---

# fix(channels): remove deleted channels from members' Chat lists

[#11333](https://github.com/macro-inc/macro/pull/11333), merged 2026-11-18.

## Symptom

Other members could still see a deleted channel or group chat in their open Chat lists until reload.

## Root cause

Deleting the channel removed its memberships before the realtime consumer looked up recipients for the delete patch.

## Fix

`ChannelDeletedMetadata` carries participant IDs captured before deletion. Soup realtime merges them with current recipients and deduplicates delivery.

## How it was found

_not recorded_

## Prevention

`crates/channels/src/domain/broker_events/test.rs` covers older events, and `crates/soup_realtime/src/inbound/kafka_consumer/test.rs` covers sending the patch to named recipients.

## Prior art

None found.
