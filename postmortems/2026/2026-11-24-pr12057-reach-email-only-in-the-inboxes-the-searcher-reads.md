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
source: enriched
---

# fix(search): reach email only in the inboxes the searcher reads

[#12057](https://github.com/macro-inc/macro/pull/12057), merged 2026-11-24.

## Symptom

Email search could include hits outside the mailboxes available to the caller. Later filtering could leave unified pages short.

## Root cause

Search filtered by mailbox owner identity, which could be common to more than one mailbox, while permissions were mailbox-specific.

## Fix

Scope email search to permitted mailbox link IDs before querying the index. Apply the same mailbox scope to simple and unified search.

## How it was found

_not recorded_

## Prevention

Add mailbox isolation coverage in `crates/search_service/src/api/search/simple/simple_unified/test/delegated_inbox.rs` and update the email search query tests.

## Prior art

None found.
