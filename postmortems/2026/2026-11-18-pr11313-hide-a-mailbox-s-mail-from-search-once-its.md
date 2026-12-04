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
source: backfilled
---

# fix(search): hide a mailbox's mail from search once its disconnect starts

[#11313](https://github.com/macro-inc/macro/pull/11313), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Disconnecting a mailbox marks its link as deleting, purges its rows in batches, and only then publishes `email.link_disconnected`, after which search-processing deletes the link's documents from the email index. A purge can run from minutes to hours, and the whole time the mailbox's unpurged mail still matches searches, both its owner's and a delegate's.

## Fix

- Email search already reads the caller's inboxes, own and delegated, to scope the query by their owners. It now reads them with `fetch_search_inboxes_for_macro_id`, which returns the id, the owner and whether `deleting_at` is set. It is the same union over `email_links` and `macro_user_links` on the same indexes, with fewer columns, replacing the call `email_search` already made, so no query is added.
- Links being disconnected go into a new `exclude_link_ids` on the email query, which becomes a `must_not` `terms` on `link_id`. It sits on the whole email clause, so it applies to every path into email search: `/search`, `/search/simple`, the internal route the AI search tools use, and hits reached through owner, delegation or thread ids.
- Scoping is by owner `user_id`, not by link, so dropping the link from the inbox list would not have hidden its mail: the owner's other links share that `user_id`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
