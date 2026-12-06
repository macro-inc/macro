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
source: enriched
---

# fix(search): quoted phrases use phrase query in email SQS

[#3473](https://github.com/macro-inc/macro/pull/3473), merged 2026-05-21.

## Symptom

A quoted phrase in email search matched messages containing the individual words anywhere in the field.

## Root cause

`opensearch_client/src/search/emails.rs` put whitespace-bearing terms in parentheses, so `simple_query_string` with the AND default treated them as separate terms.

## Fix

Quote multiword terms in both the keyword and text query builders. The search engine then treats each quoted input as a phrase.

## How it was found

_not recorded_

## Prevention

`opensearch_client/src/search/emails/test.rs` checks quoted output from both builders and verifies that the assembled email query preserves phrase syntax.

## Prior art

- [#2585](https://github.com/macro-inc/macro/pull/2585): Removed the guard that had kept this query path out of single-term searches.
