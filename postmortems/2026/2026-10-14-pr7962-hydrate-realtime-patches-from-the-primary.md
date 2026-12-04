---
pr: 7962
title: "fix(soup): hydrate realtime patches from the primary"
date: 2026-10-14
area: "soup"
crates:
  - "complete_graph"
  - "document_storage_service"
  - "graphql_soup"
paths:
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/complete_graph/src/schema/test/soup_patches.rs"
  - "crates/graphql_soup/src/lib.rs"
  - "crates/graphql_soup/src/loaders.rs"
  - "crates/graphql_soup/src/resolvers.rs"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(soup): hydrate realtime patches from the primary

[#7962](https://github.com/macro-inc/macro/pull/7962), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

`soupUpdates` patches carry only an entity id, and DSS hydrates each one through the Soup reader. That reader is replica-backed, and hydration runs about 100 ms after the write it announces, before the asynchronous streaming replica has replayed it. The patch therefore carries the pre-write row (the old `latestNonThreadMessage` and `updatedAt`). The client caches it as current and nothing re-reads it until a later write or refetch. The channel's unread notification edge reads the primary, so the dot and the row disagree.

The replica lagged up to 22 s in the minute the reported message was sent. Since Oct 11 it has lagged 5–28 s during the day, which makes the notification-triggered channel-list refetch stale too and stretches the window to tens of seconds. That lag is fixed separately in #7961.

## Fix

`soupUpdates` now hydrates through a new `SoupUpdateHydrationLoader`, built on the existing primary-backed `primary_entity_soup` with the same team-access check as the ordinary loader. This follows `AgentSessionEntityLoader` and the initiative entity loader, which already read the primary for read-after-write. REST, Soup lists and ordinary GraphQL queries stay on the replica.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
