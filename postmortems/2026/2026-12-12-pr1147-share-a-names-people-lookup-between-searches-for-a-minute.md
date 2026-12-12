---
pr: 1147
title: "fix(search): share a name's people lookup between searches for a minute"
date: 2026-12-12
area: "search"
crates:
  - "search_service"
  - "document_storage_service"
paths:
  - "crates/search/search_service/outbound/Cargo.toml"
  - "crates/search/search_service/outbound/src/people_names.rs"
  - "crates/search/search_service/outbound/src/people_names/test.rs"
  - "services/document_storage_service/src/server.rs"
  - "postmortems/2026/2026-12-12-pr1147-share-a-names-people-lookup-between-searches-for-a-minute.md"
severity: user-facing
source: written
---
# fix(search): share a name's people lookup between searches for a minute

[#1147](https://github.com/macro-inc/macro-internal/pull/1147).

## Symptom

Searches that name a person after an operator (`from:`, `author:`, `assignee:`) waited seconds before searching, and some failed to resolve the name at all after 5 seconds. A failed lookup names nobody, so documents, chats and channels by that person dropped out of the results. Nearly all of the slow lookups came from agent searches.

## Root cause

Each search resolved a typed name with its own read of the viewer's whole contact directory on the read replica (5 s statement timeout). Nothing was shared or kept. Agents send two to four searches with the same name at once, and more within the minute, so the same read ran side by side again and again. On its own the read takes well under a second for the viewers whose lookups failed. When the replica was busy, the duplicates queued behind each other and behind other reads, and every timeout coincided with replica load.

## Fix

The search's people-names adapter keeps a viewer's answer for a name for 60 s, in a bounded cache, and lookups that miss at the same time share one read through `single_flight`. The shared read runs to its end and stores its answer once, so a cancelled search still answers the next one. A failed read is not kept. The new `search.people_named` span records whether each lookup hit the cache, read, or joined another lookup's read.

## How it was found

Production traces showed the contacts lookup read slow or timing out, mostly in agent searches, and several identical reads starting together in one trace. Plans on the production replica showed the read is sub-second for the viewers whose lookups timed out. Replica metrics at each timeout showed high CPU or a deep disk queue.

## Prevention

Adapter tests check that concurrent identical lookups make one read, that a read keeps running when its lookups are cancelled, that repeated lookups make no read, that a failed read reaches every waiting lookup and is not kept, and that the span records each outcome. The span's `cache` field shows the hit and join rates in production.

## Prior art

- [#10554](https://github.com/macro-inc/macro/pull/10554): introduced `single_flight` so concurrent search permission lookups by one user share one run, on top of their short cache. It found the same gap: a cache only helps after a read finishes, and concurrent misses each ran the query. This change applies the same pattern to the people-names lookup, keys it by everything the answer depends on, and keeps errors out of the cache as that crate does.
