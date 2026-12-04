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
source: backfilled
---

# fix(search): match an email term by its words, not its punctuation

[#12002](https://github.com/macro-inc/macro/pull/12002), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

In a search across every kind of item, a word typed with a leading minus (`-lunch`) stays a search word, because nothing about it says email. For email it matched almost every message. The address clause put the raw term in a `simple_query_string`, which reads the minus as NOT: `(-lunch | -lunch@*)` matches each message whose addresses lack `lunch`. The same happened to `--force` and to a lone `-` in Mail's own search, and in `exact` matching the text clause read the minus as NOT too. Other punctuation was also read as syntax: `lunch|menu` as OR, `lunch~2` as a fuzzy match, `(lunch` as a group.

## Fix

A term's punctuation is never query syntax in email search, in the address and text clauses and in the typed `subject:`, `from:`, `to:`, `cc:` and `bcc:` conditions, which build the same clauses:

- A term of one word with only ASCII punctuation around it matches by that word, in both clauses and both match types. Before, only the partial text clause did.
- Everything else `simple_query_string` reads as syntax is escaped.
- `regexp` input keeps its punctuation, which is syntax there.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/opensearch_client/tests/content_search/email_operators.rs`

## Prior art

_not recorded_
