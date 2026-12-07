---
pr: 11999
title: "fix(search): find mail holding a hyphenated word in email search"
date: 2026-11-24
area: "search"
crates:
  - "opensearch_client"
paths:
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/query.rs"
  - "crates/opensearch_client/tests/content_search/email_operators.rs"
severity: user-facing
source: enriched
---

# fix(search): find mail holding a hyphenated word in email search

[#11999](https://github.com/macro-inc/macro/pull/11999), merged 2026-11-24.

## Symptom

Mail search missed hyphenated and punctuated words in subjects and bodies, and exclusions for those terms could fail.

## Root cause

`search/emails.rs` appended a prefix wildcard to raw terms even when the index analyzer split them into multiple tokens.

## Fix

`crates/opensearch_client/src/search/emails.rs` uses the shared term construction for analyzed multi-word terms and retains the single-word path. Phrase-prefix matching keeps the final word partial where appropriate.

## How it was found

_not recorded_

## Prevention

`crates/opensearch_client/src/search/emails/test.rs` and `tests/content_search/email_operators.rs` cover punctuation, phrase-prefix matching, and exclusions.

## Prior art

- [#11519](https://github.com/macro-inc/macro/pull/11519): Earlier shared prefix matching work in the search query builder.
