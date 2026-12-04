---
pr: 12002
title: "fix(search): match an email term by its words, not its punctuation"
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

# fix(search): match an email term by its words, not its punctuation

[#12002](https://github.com/macro-inc/macro/pull/12002), merged 2026-11-24.

## Symptom

Email searches with punctuation could match unrelated mail because the punctuation was interpreted as query syntax.

## Root cause

The email text and address clauses passed raw terms to `simple_query_string`, which interpreted characters such as a leading minus as operators.

## Fix

Normalize punctuation around a single word and escape query syntax for other literal text and address terms in `opensearch_client`. Keep regular expression matching on its explicit syntax path.

## How it was found

_not recorded_

## Prevention

Update email query tests for punctuation in text and address clauses and typed email conditions.

## Prior art

- [#11999](https://github.com/macro-inc/macro/pull/11999): addressed punctuation handling for hyphenated terms in email search.
