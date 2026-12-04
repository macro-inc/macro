---
pr: 1679
title: "fix: slow email contact search query"
date: 2026-02-25
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/email_contact_search/.sqlx/query-f6c4c0739b4275d5c705ea9e73f267bf7e2653c727748974be3cd7f05a36d6b5.json"
  - "rust/cloud-storage/email_contact_search/.sqlx/query-f96e780308acab3ec9c85de53b8c74e61e9a7d3765ff98d2a8a7291c7b796a89.json"
  - "rust/cloud-storage/email_contact_search/src/lib.rs"
  - "rust/cloud-storage/macro_db_client/migrations/20260225200000_add_email_messages_from_name_trgm.sql"
severity: user-facing
source: backfilled
---

# fix: slow email contact search query

[#1679](https://github.com/macro-inc/macro/pull/1679), merged 2026-02-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The search_email_contacts query was taking ~22s (up to ~1min under load) for users with large mailboxes. Root cause: the query walked all threads in timestamp order and ran 6 EXISTS
  sub-checks per thread. For user@example.com (69K threads), it scanned ~15K threads before finding 26 matches, hitting 2.8M buffer pages — 60% of which came from the GIN trigram index on
  email_message_recipients.name being invoked ~20K times.

  Rewrote the query to invert the search direction (contact-first instead of thread-first):

  1. matching_contacts CTE — single GIN scan to find contacts matching the search term, scoped by link_id
  2. matching_thread_ids CTE — 4 UNION ALL branches (sender by contact ID, sender by from_name, recipient by contact ID, recipient by name override), deduped once with SELECT DISTINCT
  3. paginated_threads CTE — JOIN the distinct matching thread set to email_threads, apply cursor + ORDER BY + LIMIT
  4. CROSS JOIN LATERAL — unchanged, only runs on the final ~26 paginated threads

  Also re-added the GIN trigram index on email_messages.from_name (was dropped in #1607 because the old query never used it). The new contact-first query benefits from it since the
  from_name ILIKE branch is now the dominant cost (~70% of execution time without the index).

  Results on prod (user@example.com, term "tisch"):
  Execution time: 22,395 ms → 197 ms
  Buffer hits: 2,809,297 → 43,455

  Output verified identical to the original query.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
