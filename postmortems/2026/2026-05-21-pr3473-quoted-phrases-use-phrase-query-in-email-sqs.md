---
pr: 3473
title: "fix(search): quoted phrases use phrase query in email SQS"
date: 2026-05-21
area: "search"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/search/emails.rs"
  - "rust/cloud-storage/opensearch_client/src/search/emails/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): quoted phrases use phrase query in email SQS

[#3473](https://github.com/macro-inc/macro/pull/3473), merged 2026-05-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The email simple_query_string builders rendered a whitespace-bearing term (i.e. one that came from a user-quoted phrase via `split_search_terms`) as `(reply test)`, which under `default_operator: "AND"` parses as `reply AND test` anywhere in the field instead of as an adjacent phrase — so `"reply test"` was returning every email containing both words somewhere. Wrap those terms in quotes so they emit as phrase queries.

Regression dates to #2585 (where the multi-term-only guard around the SQS path was dropped), not #3402 — the documents path already handles whitespace terms as `match_phrase` in both flat and join shapes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
