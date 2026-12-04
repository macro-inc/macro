---
pr: 2778
title: "fix(search): prefix-match text fields for email search"
date: 2026-04-22
area: "search"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/search/emails.rs"
  - "rust/cloud-storage/opensearch_client/src/search/emails/test.rs"
  - "rust/cloud-storage/opensearch_client/src/search/unified/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): prefix-match text fields for email search

[#2778](https://github.com/macro-inc/macro/pull/2778), merged 2026-04-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Email search emitted a single `simple_query_string` of `(term | term@*)` across both keyword address fields and text-analyzed fields. The `@*` branch needed a literal `@`, so partial-word queries like `scri` couldn't match the token `script` in `subject` / `content` / display-name fields.
- Split the SQS into two clauses joined by `bool.should`/`minimum_should_match: 1`:
  - **Keyword address fields** (`sender`, `reply_to`, `recipients`, `cc`, `bcc`) keep the explicit `(term | term@*)` — local-parts still have to match exactly, no leakage across addresses.
  - **Text fields** (`subject`, `content`, `sender_name`, `recipient_names`, `cc_names`, `bcc_names`) use `term*` so prefixes match tokens.
- Terms shorter than 3 chars skip the `*` to cap `max_clause_count` expansion.

## How it was found

_not recorded_

## Prevention

Ran old vs. new against prod OpenSearch for a real user's `emails_v2` mailbox with the `importance=true` filter applied:

| query | old | new |
|---|:-:|:-:|
| `script` (importance=true) | 5 | 5 |
| `scri` (importance=true) | **0** (bug) | **5** |
| `script` (no filter) | 7 | 8 |
| `scri` (no filter) | 0 | 9 |

No regression on the working case; prefix bug resolved.

## Prior art

_not recorded_
