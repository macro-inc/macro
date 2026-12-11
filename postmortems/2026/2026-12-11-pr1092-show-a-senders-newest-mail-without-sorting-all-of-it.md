---
pr: 1092
title: "fix(search): show a sender's newest mail without sorting all of it"
date: 2026-12-11
area: "search"
crates:
  - "document_storage_service"
  - "email_db_client"
  - "opensearch_client"
  - "opensearch_types"
  - "search_service"
paths:
  - ".sqlx/query-0353b247baf4749186de07fbc22c5bc84889aa0cff3b77040fee1bf0b0155491.json"
  - ".sqlx/query-9be63bfe587eb9968484234da1a1886f51d5734241126eb2148061789bac903e.json"
  - ".sqlx/query-ae45d4061c905393bd6c99767697489c647d731c9b5052581109000074e5980f.json"
  - ".sqlx/query-c6f81318d527360ac52cebc55f6e1c680909c3bb75e29f7bccc40b81424ae2b1.json"
  - "Cargo.lock"
  - "crates/clients/vendors/opensearch_client/src/search/emails.rs"
  - "crates/clients/vendors/opensearch_client/src/search/emails/test.rs"
  - "crates/clients/vendors/opensearch_client/src/search/unified.rs"
  - "crates/email/email_db_client/src/threads/mod.rs"
  - "crates/email/email_db_client/src/threads/sender_mail.rs"
  - "crates/email/email_db_client/src/threads/sender_mail/test.rs"
  - "crates/search/search_service/core/src/access/test.rs"
  - "crates/search/search_service/core/src/content.rs"
  - "crates/search/search_service/core/src/email_search.rs"
  - "crates/search/search_service/core/src/email_search/test.rs"
  - "crates/search/search_service/core/src/lib.rs"
  - "crates/search/search_service/core/src/sender_narrowing.rs"
  - "crates/search/search_service/core/src/sender_narrowing/test.rs"
  - "crates/search/search_service/core/src/unified_page.rs"
  - "crates/search/search_service/core/src/unified_page/test.rs"
  - "crates/search/search_service/core/src/unified_page/test/paging.rs"
  - "crates/search/search_service/core/src/unified_search.rs"
  - "crates/search/search_service/core/src/unified_search/test.rs"
  - "crates/search/search_service/inbound/src/api/search/email_correspondents/test.rs"
  - "crates/search/search_service/inbound/src/api/search/simple/simple_unified.rs"
  - "crates/search/search_service/inbound/src/api/search/simple/simple_unified/test.rs"
  - "crates/search/search_service/outbound/Cargo.toml"
  - "crates/search/search_service/outbound/src/adapters.rs"
  - "crates/search/search_service/outbound/src/email_search.rs"
  - "crates/search/search_service/outbound/src/email_search/test.rs"
  - "crates/types/models/opensearch_types/src/search/emails.rs"
  - "crates/types/models/opensearch_types/src/search/unified.rs"
  - "postmortems/2026/2026-12-11-pr1092-show-a-senders-newest-mail-without-sorting-all-of-it.md"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/api/delegated_search_test.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: written
---
# fix(search): show a sender's newest mail without sorting all of it

[#1092](https://github.com/macro-inc/macro-internal/pull/1092).

## Symptom

A unified search for one sender's mail (`from:<address>`) showed its first page after 3 to 7 seconds when that sender had written the caller a lot of mail, around 100k messages for a busy one.

## Root cause

`from:` matched every message from the address. The unified sort is a Painless `_script` sort (sent time, else updated time, then entity and message id), so OpenSearch read doc values for every match before it could return 25 of them. The date fields are `index: false`, and nothing in the query narrowed the set being sorted.

## Fix

Read the sender's newest N received messages from Postgres through the `(from_contact_id, received time)` index, search the sender's own mail only in their threads, and end the page at the oldest of them. The bound is exact: every message from the sender newer than it is in the window, so the page matches today's results and order. Searches that cannot be bounded this way, and any search before the index exists, keep the previous path. The narrowed request took about 100 ms warm on the production cluster against about 4 s cold for the original.

## How it was found

Production traces of slow unified searches, then the OpenSearch slow log and profiles of the same request run narrowed and unnarrowed against the production cluster.

## Prevention

A fake world in `sender_narrowing/test.rs` pages through narrowed and unnarrowed searches side by side and asserts identical hits and order, with no hit at or past a bounded page's bound. A mutation run of ten breaks in the bound logic is caught by it. The unified span records which path ran (`search.sender_path`) and the window size, so a regression shows in traces.

## Prior art

- [#4346](https://github.com/macro-inc/macro/pull/4346): unified search pages by distinct entity and computes the cursor from them; a page that ends early at a bound must still give a correct cursor, which the bound cursor here follows.
- [#565](https://github.com/macro-inc/macro-internal/pull/565): bounded the `from:` correspondent suggestions query on the emails index; the only earlier `from:` work, on suggestions rather than the unified sort.
- [#999](https://github.com/macro-inc/macro-internal/pull/999): moved search's narrowing work out of OpenSearch onto a Postgres index on the access-list path, the same remedy applied here.
