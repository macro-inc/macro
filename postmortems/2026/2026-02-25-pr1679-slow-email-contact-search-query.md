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
source: enriched
---

# fix: slow email contact search query

[#1679](https://github.com/macro-inc/macro/pull/1679), merged 2026-02-25.

## Symptom

Email contact search took about 22 seconds on a large mailbox and up to about a minute under load.

## Root cause

The query in `search_email_contacts` scanned threads in timestamp order and ran six correlated existence checks, repeatedly probing recipient names with the trigram index.

## Fix

Find contacts for the email link first, then union and deduplicate thread IDs matched by sender and recipient names or contact IDs. Paginate the matched thread set before loading result details. Restore the sender-name trigram index in `20260225200000_add_email_messages_from_name_trgm.sql`.

## How it was found

The PR body reports measured execution time and buffer reads on a large mailbox. It also reports identical output for the old and new query in that comparison.

## Prevention

No new regression test added.

## Prior art

- [#1607](https://github.com/macro-inc/macro/pull/1607): Removed the sender-name index when the previous query did not use it.
