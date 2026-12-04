---
pr: 2628
title: "fix(search): precise email-address highlighting"
date: 2026-04-16
area: "search"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/search/emails.rs"
  - "rust/cloud-storage/opensearch_client/src/search/emails/test.rs"
  - "rust/cloud-storage/opensearch_client/src/search/model/mod.rs"
  - "rust/cloud-storage/opensearch_client/src/search/model/test.rs"
severity: user-facing
source: enriched
---

# fix(search): precise email-address highlighting

[#2628](https://github.com/macro-inc/macro/pull/2628), merged 2026-04-16.

## Symptom

Searching for an email address could highlight its domain in unrelated addresses and split a matching address into two highlights.

## Root cause

`build_simple_query_string` passed addresses as unquoted terms, letting analyzed fields match their tokens separately. The highlighter also emitted separate spans around the tokens on either side of the at sign.

## Fix

`search/emails.rs` quotes address terms for phrase matching. `search/model/mod.rs` merges adjacent highlighted tokens across the at sign during fragment normalization.

## How it was found

The PR body records a search that highlighted a domain inside an unrelated address.

## Prevention

`rust/cloud-storage/opensearch_client/src/search/emails/test.rs` tests phrase quoting alone and with another word. `rust/cloud-storage/opensearch_client/src/search/model/test.rs` tests span merging and unchanged standalone fragments.

## Prior art

None found.
