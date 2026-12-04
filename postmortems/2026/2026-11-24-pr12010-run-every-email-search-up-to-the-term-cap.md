---
pr: 12010
title: "fix(search): run every email search up to the term cap"
date: 2026-11-24
area: "search"
crates:
  - "opensearch_client"
  - "opensearch_query_builder"
  - "search_service"
paths:
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/terms.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "crates/opensearch_client/tests/content_search/email_operators.rs"
  - "crates/opensearch_query_builder/src/query/match_bool_prefix.rs"
  - "crates/opensearch_query_builder/src/query/match_bool_prefix/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): run every email search up to the term cap

[#12010](https://github.com/macro-inc/macro/pull/12010), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

OpenSearch refuses a query of more than 1,024 clauses on an index shard (`too_many_nested_clauses`). A search of email alone then fails with a 500. A search of several kinds answers 200 with the mail missing, because only the email shards fail. Two kinds of email search reached the limit.

**One ordinary term, on main since hyphenated words became phrase prefixes.** OpenSearch reads `CO₂` and `km²` as the one word `co` or `km`, and a Thai run as one token, where UAX #29 finds several words. Email search matched such a term as a `match_phrase_prefix`, and OpenSearch turns a phrase prefix of one token into a clause for each word that shares it, up to 256 in each of six text fields. Where 256 words share the prefix in every field, the one term is refused. Two such terms were refused on the profiling index below.

**A long search, below the 50-term cap the search service enforces.** The email text query built up to 26 clauses per plain word, and more for anything the analyzer splits. On a local OpenSearch 3.5 with the real indices and the request bodies the crate builds, trying every even number of terms:

| Terms | Refused from | Now |
| --- | --- | --- |
| plain words, minus words | 40 | runs at 50 |
| hyphenated words, two-character CJK words | 28 | runs at 50 |
| dates (`2025-03-01`) | 24 | runs at 50 |
| three-character CJK words | 22 | runs at 50 |
| URLs | 18 | runs at 50 |
| UUIDs | 16 | runs at 50 |
| 40 emoji | 6 | runs at 50 |
| 40 one-letter segments joined by hyphens | 4 | runs at 50 |

Documents, channel messages, calls, projects, calendar events and agent sessions run every row at 50 terms except the last two.

## Fix

1. **A term the tokenizer may read as one token is never a phrase prefix.** Only a term that is certainly several tokens (`follow-up`, `AT&T`, `東京都`) stays one. Any other partial term that is not a plain word (`CO₂`, `฿500`, a Thai run, `lunch🎉`) is an all-words `match_bool_prefix`: the analyzer decides its tokens, and it costs a clause per token whatever shares its prefix. The query builder gains that query's `operator`.
2. **The address fields are two clauses instead of one.** Whole addresses get `(term | term@*)` and the `.parts` sub-fields get the term. One clause ran both patterns over all ten fields, and `term@*` can never match an address segment.
3. **A search whose terms and typed conditions would cost more than 960 clauses is built in a compact form.** Every term that is not a prefix is quoted, so it costs one clause per field, and whole addresses match by local part only. Fifty terms of any kind then cost 800. `clauses` estimates the cost from above, per token and field.
4. **The 50-term cap** also counts the `text_matches` an API request sends in its email filters, which were uncounted and reached the same limit.

The term matching moves from `emails.rs` to `emails/terms.rs`, which would have passed the file-length rule otherwise.

## How it was found

_not recorded_

## Prevention

`email_operators.rs` runs against a real OpenSearch. `a_term_of_one_token_finds_its_mail_whatever_shares_its_prefix` and `a_search_at_the_term_cap_finds_the_mail_that_holds_every_term` fail on main. The second runs 19 shapes of term at four counts up to 50, in partial and exact matching, as terms beside every filter and as left-out words, on mail whose six text fields all hold every term.

## Prior art

_not recorded_
