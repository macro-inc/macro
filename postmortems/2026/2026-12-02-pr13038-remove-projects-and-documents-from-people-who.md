---
pr: 13038
title: "fix(soup-realtime): remove projects and documents from people who lose access"
date: 2026-12-02
area: "soup-realtime"
crates:
  - "agent_harness_service"
  - "ai_tools"
  - "document_storage_service"
  - "documents"
  - "entity_access"
  - "initiative"
  - "search_processing_service"
  - "soup_realtime"
  - "webhook"
paths:
  - ".sqlx/query-7c3488ebb6c9e4a63464cf712c83562849e1e6682d8af1db5a4c162c2a78b349.json"
  - ".sqlx/query-892bc28b71266d791c42b239b76acfc6667400f846e3dd698af89058ecb186e9.json"
  - ".sqlx/query-b6a16240392efd57647bc58dab943cbfb98d26bc2739015c2656aa1e1c438dcc.json"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/documents/AGENTS.md"
  - "crates/documents/src/domain/activity/test.rs"
  - "crates/documents/src/domain/events.rs"
  - "crates/documents/src/domain/events/test.rs"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/domain/service.rs"
  - "crates/documents/src/domain/service/tests.rs"
  - "crates/entity_access/AGENTS.md"
  - "crates/entity_access/src/domain/models.rs"
  - "crates/entity_access/src/domain/models/test.rs"
  - "crates/entity_access/src/domain/ports.rs"
  - "crates/entity_access/src/domain/service.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/entity_audiences.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/entity_audiences/test.rs"
  - "crates/entity_access/tests/current_entity_users.rs"
  - "crates/initiative/AGENTS.md"
  - "crates/initiative/src/domain/activity/test.rs"
  - "crates/initiative/src/domain/events.rs"
  - "crates/initiative/src/domain/resources.rs"
  - "crates/initiative/src/domain/service.rs"
  - "crates/initiative/src/domain/service/test/events.rs"
  - "crates/initiative/src/domain/service/test/initial_properties.rs"
  - "crates/initiative/src/domain/service/test/reads.rs"
  - "crates/initiative/src/domain/service/test/telemetry.rs"
  - "crates/initiative/src/outbound/event_publisher/test.rs"
  - "crates/initiative/src/outbound/pg_initiative_repo/test/toolset.rs"
  - "crates/initiative/src/outbound/pg_initiative_repo/test/toolset/reads.rs"
  - "crates/initiative/src/outbound/resources.rs"
  - "crates/soup_realtime/AGENTS.md"
  - "crates/soup_realtime/src/domain/models.rs"
  - "crates/soup_realtime/src/domain/ports.rs"
  - "crates/soup_realtime/src/domain/service.rs"
  - "crates/soup_realtime/src/domain/service/test.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test/channel_events.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test/folder_events.rs"
  - "crates/soup_realtime/src/outbound/entity_access.rs"
  - "crates/soup_realtime/src/outbound/entity_access/test.rs"
  - "crates/webhook/src/domain/ingestion.rs"
  - "crates/webhook/src/domain/ingestion/test.rs"
  - "services/agent_harness_service/src/cognition/server.rs"
  - "services/document_storage_service/src/server.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: backfilled
---

# fix(soup-realtime): remove projects and documents from people who lose access

[#13038](https://github.com/macro-inc/macro/pull/13038), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Narrowing who can see a project or document published a Soup update only to
the current accessors, read after the write. This covered removing a member
from a project, turning off a link share or team share, removing a viewer, and
moving a document out of a shared folder. The person who lost access received
nothing, so the project or document stayed listed and open for them until they
reloaded. Channels already handle the same case for former members.

## Fix

```
initiative update / document edit (member removal, sharing change, folder move)
   before = current audience(id)   ─┐  uncached reads; an initiative adds the
   write                            │  owner's team when its link share is TEAM
   after  = current audience(id)   ─┘  a failed read → warn, lost_access = []
   event.lost_access = before − after   (at most 1,000)
        │
        ▼
soup_realtime consumer
   Updated(entity)                                   → current accessors
   only_for_former_accessors(Deleted(entity), lost)  → lost − accessors read now
        (one uncached read per entity per batch, shared with that entity's update)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/documents/src/domain/service/tests.rs`
- `crates/entity_access/tests/current_entity_users.rs`

## Prior art

_not recorded_
