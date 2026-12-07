---
pr: 11313
title: "fix(search): hide a mailbox's mail from search once its disconnect starts"
date: 2026-11-18
area: "search"
crates:
  - "email_db_client"
  - "opensearch_client"
  - "search_service"
paths:
  - ".sqlx/query-cb0814ca13640a8b608558c3e92d1022a0c10c4cdbd603565976b7eed9bad663.json"
  - "crates/email_db_client/src/links/get.rs"
  - "crates/email_db_client/src/links/get/test.rs"
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/simple/filter.rs"
severity: user-facing
source: enriched
---

# fix(search): hide a mailbox's mail from search once its disconnect starts

[#11313](https://github.com/macro-inc/macro/pull/11313), merged 2026-11-18.

## Symptom

A disconnecting mailbox could remain visible in email search while data purge and indexing caught up.

## Root cause

Search scoped hits by inbox owners, while the index cleanup event was published only after mailbox purge.

## Fix

The mailbox lookup supplies link IDs and deletion state. The email query excludes hits belonging to those disconnecting links across the search entry points.

## How it was found

_not recorded_

## Prevention

`email_db_client/src/links/get/test.rs` and `opensearch_client/src/search/emails/test.rs` cover inbox state and query exclusions.

## Prior art

None found.
