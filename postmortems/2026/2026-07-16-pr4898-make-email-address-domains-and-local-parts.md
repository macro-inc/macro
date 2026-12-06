---
pr: 4898
title: "fix(search): make email address domains and local parts searchable"
date: 2026-07-16
area: "search"
crates:
  - "opensearch_client"
paths:
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "infra/stacks/opensearch/helpers/constants.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_indices.ts"
severity: user-facing
source: enriched
---

# fix(search): make email address domains and local parts searchable

[#4898](https://github.com/macro-inc/macro/pull/4898), merged 2026-07-16.

## Symptom

Email search missed threads when a search term appeared only in a participant's email domain.

## Root cause

`search/emails.rs` queried address fields indexed as keywords, using full-address and exact local-part matching.

## Fix

Add the email part analyzer to the new email index and query the address segment subfields alongside raw addresses. Match bare words as whole segments and dotted terms as phrases.

## How it was found

_not recorded_

## Prevention

Added a dotted-term phrase case in `crates/opensearch_client/src/search/emails/test.rs` and updated unified query expectations in `search/unified/test.rs`.

## Prior art

None found.
