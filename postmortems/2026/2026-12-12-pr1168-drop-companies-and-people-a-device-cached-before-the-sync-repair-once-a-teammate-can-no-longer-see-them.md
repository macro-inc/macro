---
pr: 1168
title: "fix(crm): drop companies and people a device cached before the sync repair once a teammate can no longer see them"
date: 2026-12-12
area: "crm"
crates:
  - "web"
  - "docs"
  - "cache_core"
  - "soup_filter_cache_adapter"
paths:
  - "apps/web/src/lib/graphql-cache/sync-protocol.ts"
  - "apps/web/src/lib/queries/soup/sync/stream.test.ts"
  - "apps/web/src/lib/queries/soup/sync/telemetry.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-visibility.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-visibility.ts"
  - "crates/local_cache/cache_core/src/engine/sync.rs"
  - "crates/local_cache/cache_core/src/engine/sync/membership.rs"
  - "crates/local_cache/cache_core/src/sync.rs"
  - "crates/local_cache/cache_core/src/sync/run.rs"
  - "crates/local_cache/cache_core/src/sync/test.rs"
  - "crates/local_cache/cache_core/tests/sync/lane_completion.rs"
  - "crates/local_cache/cache_core/tests/sync/main.rs"
  - "crates/local_cache/soup_filter_cache_adapter/src/crm.rs"
  - "crates/local_cache/soup_filter_cache_adapter/src/crm/test.rs"
  - "crates/local_cache/soup_filter_cache_adapter/src/crm/test/listing_judgment.rs"
  - "crates/local_cache/soup_filter_cache_adapter/src/host_projections.rs"
  - "docs/architecture/streamed-cache-sync.md"
severity: user-facing
source: written
---

# fix(crm): drop companies and people a device cached before the sync repair once a teammate can no longer see them

[#1168](https://github.com/macro-inc/macro-internal/pull/1168).

## Symptom

After the CRM membership listings shipped, a company an owner made private stayed in a teammate's search and @ menu, offline too. Opening it said the company couldn't be loaded. The same company was removed correctly once a whole sync after the update had recorded it.

## Root cause

A membership listing deletes the records a scope lane recorded as members that it no longer lists, and only a scope lane's page records a member. The CRM company lane existed before the listings did, so it had cached companies without recording them. After the update, a completed lane only catches up on changes, so an unchanged company was never recorded. The listing finding unrecorded companies sends the lanes back for a whole pass, but a company already private is never returned by the server, so it was never recorded and never deleted. No listing had a way to judge records cached before it existed; documents had the same gap at the streamed sync's rollout.

## Fix

The first complete run of a listing on a cache judges the cached records of its types that are not members. For the CRM listings the Soup host evaluates the listing's own filter over the local index, keeps what the listing names, records with a queued write, records whose cached update time (a company's last interaction) is within the sync's catch-up overlap of the pass (the listing may have missed them), what the filter excludes by the cached facts (an archived company), and contacts that share a cached email with a listed one or have none cached. The engine keeps fenced records and deletes the rest like unlisted members. The web fences records whose archive or restore it confirms, so a listing that read the server first can't delete them. The counts are recorded on the sync stream span.

## How it was found

The dev walk of the missed-removal repair (#1157): one of two records made private before the device's first post-update full sync stayed in search and the @ menu across two sessions, while the repeat after a full sync passed.

## Prevention

- A test on the Turso cache with the Soup host caches four companies the way a pre-update build did, marks one stale from a list, and runs the companies listing's real request: the private company leaves, the listed one, the archived one and the one with a queued write stay, and the counts match. It fails with the judgment off.
- A test shows a wrongly deleted company comes back on its next read and in local lists.
- Tests check a listing cut short judges nothing, a complete one judges once, a fenced record is kept and counted, contacts sharing an email with a listed one are kept, and a host that doesn't judge leaves the judgment for later.
- Tests feed the server catalog's own listing inputs through the local filter, keep a company changed near the pass, and judge more than one page of cached records.
- A web test checks the counts reach the stream span.

## Prior art

- [#1157](https://github.com/macro-inc/macro-internal/pull/1157): added the CRM membership listings; this closes the gap it left for records cached before them.
- [#12027](https://github.com/macro-inc/macro/pull/12027): introduced the streamed sync and `documents-ids`, which started with empty members and had the same gap for documents cached before it.
- [#837](https://github.com/macro-inc/macro-internal/pull/837): a repeated settled authority must not clear the cache again; the same reason the judgment runs once and records it.
- `crm::first_page_updates` in `soup_filter_cache_adapter`: the CRM list reconciliation whose local filter translation the judgment reuses.
