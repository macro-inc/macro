---
pr: 12057
title: "fix(search): reach email only in the inboxes the searcher reads"
date: 2026-11-24
area: "search"
crates:
  - "email_db_client"
  - "opensearch_client"
  - "search_service"
paths:
  - ".sqlx/query-cb0814ca13640a8b608558c3e92d1022a0c10c4cdbd603565976b7eed9bad663.json"
  - ".sqlx/query-fc4753f6bff60a7546313858b4a824095891a3cd7a33ee7b3d5b70fbb24c60a0.json"
  - "Cargo.lock"
  - "crates/email_db_client/src/links/get.rs"
  - "crates/email_db_client/src/links/get/test.rs"
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/search/builder.rs"
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "crates/opensearch_client/tests/content_search/email_operators.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/Cargo.toml"
  - "crates/search_service/src/api/search/simple/filter.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test/delegated_inbox.rs"
  - "crates/search_service/src/domain/email_search.rs"
  - "crates/search_service/src/domain/email_search/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): reach email only in the inboxes the searcher reads

[#12057](https://github.com/macro-inc/macro/pull/12057), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Email search filtered the index by the owners of the inboxes the searcher can reach. The index files every inbox of one person under that person's `user_id`, and inboxes are delegated one at a time (`macro_user_links.link_id`). So someone delegated one of a person's inboxes reached all of that person's inboxes:

- `/search/simple` returned hits from the owner's other inboxes, with each hit's sender, recipients, cc, bcc, sent time, and the subject and content snippets that matched. Naming one of those inboxes in the request's inbox filter returned them too.
- `/search`, which is also the internal route the AI search tools, skills and routine drafting call, dropped those hits at enrichment. They still used up page slots, so pages came back short. A thread in the owner's other inbox that was shared with the searcher came back even when the request left shared threads out.

The inbox set itself was right: `fetch_search_inboxes_for_macro_id` returns the same inboxes as `fetch_inboxes_for_macro_id`, the searcher's own plus those delegated to them. The owner ids built from it were the problem. A new test that searches through both routes against Postgres and OpenSearch fails on main for every case above.

## Fix

Email search now matches mail by the inbox that holds it (`link_id`), not by the person who owns that inbox (`user_id`). Access is granted per inbox, so the filter has to name inboxes: an owner id stands for every inbox that person has, including ones never delegated. Calendar event search already scopes its own events by inbox (`source_link_id`).

Every email document is written with the `link_id` of its message's inbox (`search_processing_service`'s `upsert_args`). A read-only check of the production index found no document without one, so no document stops matching for its own inbox's readers.

```
before:  user_id ∈ owners(inboxes)   OR  entity_id ∈ named threads
after:   link_id ∈ inboxes           OR  entity_id ∈ named threads
```

Named threads are the shares the request includes, or with `ids_only` the only threads searched: Drive folders, the Sent, Drafts and Calendar allowlists, and shares only. Those paths are unchanged. The request's own inbox filter (`link_ids`) and the exclusion of inboxes being disconnected (`exclude_link_ids`) still apply on top.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/opensearch_client/tests/content_search/email_operators.rs`

## Prior art

_not recorded_
