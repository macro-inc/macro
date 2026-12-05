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
source: enriched
---

# fix(search): prefix-match text fields for email search

[#2778](https://github.com/macro-inc/macro/pull/2778), merged 2026-04-22.

## Symptom

Email searches using an incomplete word returned no matches even when the corresponding complete word matched the subject, body or a display name.

## Root cause

The same exact-term and address-local-part expression was used across keyword and analyzed text fields in `search/emails.rs`.

## Fix

Split keyword addresses and analyzed text into two alternative query clauses. Keep exact local-part matching for addresses and apply prefix matching to eligible text terms of at least three characters.

## How it was found

The PR body records a side-by-side OpenSearch comparison where a prefix returned zero results before the change and five after with the importance filter enabled.

## Prevention

Update tests in `opensearch_client/src/search/emails/test.rs` for the keyword and prefix query builders and update the unified search tests in `search/unified/test.rs`.

## Prior art

- [#2628](https://github.com/macro-inc/macro/pull/2628): Earlier change to exact address matching and highlighting in the same email search query.
