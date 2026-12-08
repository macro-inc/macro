---
pr: 14728
title: "fix(search-processing): narrow stale document chunk cleanup"
date: 2026-12-08
area: "search-processing"
crates:
  - "opensearch_client"
paths:
  - "Cargo.lock"
  - "crates/clients/vendors/opensearch_client/Cargo.toml"
  - "crates/clients/vendors/opensearch_client/AGENTS.md"
  - "crates/clients/vendors/opensearch_client/README.md"
  - "services/search_processing_service/AGENTS.md"
  - "crates/clients/vendors/opensearch_client/src/delete/document.rs"
  - "crates/clients/vendors/opensearch_client/src/document.rs"
  - "crates/clients/vendors/opensearch_client/src/upsert/document/test.rs"
severity: user-facing
source: written
---

# fix(search-processing): narrow stale document chunk cleanup

[#14728](https://github.com/macro-inc/macro/pull/14728); merged 2026-12-08.

## Symptom

Document reindex cleanup occupied a live search worker for over a minute,
contributing to delayed processing of other changes.

## Root cause

Stale-chunk cleanup inherited the full-document deletion helper's unrouted
search and forced refresh. All parent and chunk writes use document-ID routing,
so searching every shard is unnecessary. Traces locate the delay in cleanup;
they do not prove which server phase caused the long tail. Forced refreshes
are index-wide even when the delete query is routed.

## Fix

Route stale-chunk cleanup by document ID and rely on scheduled refreshes.
Keep full-document and owner deletes unchanged. Record per-attempt elapsed
and server timings, HTTP status, exception type and response counters without
response bodies or reason text.
Preserve refusal classification, dropped-connection resends, and failures on
partial deletion or timeout. Deleted chunks may remain searchable until the
next refresh. The existing snapshot limitation remains: a chunk added and
removed before refresh can survive until a later reindex.

## How it was found

Production traces isolated cleanup from document writes. Writer history,
index-wide routing-presence counts, and a bounded sample across all shards
supported document-ID routing; the sample was not an exhaustive equality scan.
A request-contract regression failed on the old unrouted, forced-refresh call.

## Prevention

Contract regressions check routing, preserved IDs, unchanged full-delete
refreshes, body-free errors and refusal classification. A correlated exported
trace checks counters and absent optional values. A three-shard fixture covers
no-op and deleting cleanup, parent/current-chunk preservation, delayed search
visibility, and removal of an unrefreshed chunk on a later reindex.

## Prior art

- [#11445](https://github.com/macro-inc/macro/pull/11445) introduced stale-chunk cleanup and documented its snapshot window;
  preserve its partial-failure and timeout handling.
- [#11368](https://github.com/macro-inc/macro/pull/11368) removed forced email refreshes to reduce worker backpressure.
- [#11389](https://github.com/macro-inc/macro/pull/11389) classified write refusals for backoff; retain this without bodies.
- [#9532](https://github.com/macro-inc/macro/pull/9532) preserves HTTP status ahead of JSON parsing.
- [#9719](https://github.com/macro-inc/macro/pull/9719) retries dropped connections and reports terminal errors outside retries.
