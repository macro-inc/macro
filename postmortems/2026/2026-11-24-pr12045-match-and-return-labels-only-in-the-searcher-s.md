---
pr: 12045
title: "fix(search): match and return labels only in the searcher's own inboxes"
date: 2026-11-24
area: "search"
crates:
  - "opensearch_client"
  - "search_service"
paths:
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/model.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/tests/content_search/email_operators.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/email/test.rs"
  - "crates/search_service/src/api/search/simple/filter.rs"
severity: user-facing
source: enriched
---

# fix(search): match and return labels only in the searcher's own inboxes

[#12045](https://github.com/macro-inc/macro/pull/12045), merged 2026-11-24.

## Symptom

Email search could match or return another mailbox owner's private labels on a shared thread.

## Root cause

The search index queried message label names without constraining them to mailboxes whose labels the caller could read. Search enrichment returned the indexed names regardless of mailbox.

## Fix

The email search query scopes label matching by `label_link_ids`, which contains the caller's own or managed inboxes. Results also withhold labels outside that scope.

## How it was found

New email operator tests reproduced both behaviors on main.

## Prevention

`crates/opensearch_client/tests/content_search/email_operators.rs` covers label operators, and `crates/search_service/src/api/search/email/test.rs` checks returned labels.

## Prior art

- [#11050](https://github.com/macro-inc/macro/pull/11050): previously moved email filter application before pagination.
