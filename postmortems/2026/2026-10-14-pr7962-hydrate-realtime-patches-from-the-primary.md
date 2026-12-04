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
source: enriched
---

# fix(soup): hydrate realtime patches from the primary

[#7962](https://github.com/macro-inc/macro/pull/7962), merged 2026-10-14.

## Symptom

A DM row could show the previous message's timestamp while its unread dot already
reflected the new message.

## Root cause

`soupUpdates` hydrated entity IDs through a replica-backed reader immediately after the
primary write. The replica could return the row before replaying the write.

## Fix

`crates/graphql_soup/src/loaders.rs` adds `SoupUpdateHydrationLoader` for realtime
patches. `services/document_storage_service/src/server.rs` wires it to the
primary-backed Soup reader with the same access check.

## How it was found

A reported message showed mismatched timestamp and unread state, and database telemetry
measured up to 22 seconds of replica lag in the same minute.

## Prevention

`crates/complete_graph/src/schema/test/soup_patches.rs` tests subscription hydration
using separate readers and `src/schema/test.rs` updates authenticated subscription
coverage.

## Prior art

- [#7961](https://github.com/macro-inc/macro/pull/7961): Addresses the replica lag that amplified the stale hydration window.
- [#7692](https://github.com/macro-inc/macro/pull/7692): Uses a primary-backed read for a related read-after-write requirement.
