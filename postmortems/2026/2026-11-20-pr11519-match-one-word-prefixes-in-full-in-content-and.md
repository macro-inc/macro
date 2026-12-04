---
pr: 11519
title: "fix(search): match one-word prefixes in full in content and names"
date: 2026-11-20
area: "search"
crates:
  - "opensearch_client"
  - "search_service"
paths:
  - "Cargo.lock"
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/Cargo.toml"
  - "crates/opensearch_client/src/search/builder/test.rs"
  - "crates/opensearch_client/src/search/documents/test.rs"
  - "crates/opensearch_client/src/search/query.rs"
  - "crates/opensearch_client/src/search/query/test.rs"
  - "crates/opensearch_client/tests/content_search.rs"
  - "crates/opensearch_client/tests/content_search/fixtures.rs"
  - "crates/opensearch_client/tests/content_search/main.rs"
  - "crates/opensearch_client/tests/content_search/oracle.rs"
  - "crates/search_service/src/api/search/terms.rs"
severity: user-facing
source: backfilled
---

# fix(search): match one-word prefixes in full in content and names

[#11519](https://github.com/macro-inc/macro/pull/11519), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

#11475 made single ASCII words match content as an uncapped prefix. Every other partial term still ran `match_phrase_prefix` with `max_expansions: 256`, which keeps only the first 256 indexed words of a shard that start with the prefix, before access filtering. A word that sorts later silently never matches. That covered:

- content terms with punctuation or non-ASCII letters (`con.`, `naï`);
- every name and title search (`create_query`'s partial arm): document, call, project, calendar and agent-session names, email subjects, and channel message content.

## Fix

The per-term rule now asks how many words the term is before querying. It uses Unicode UAX #29 word boundaries (`unicode-segmentation`, already a workspace dependency), the boundaries the standard tokenizer uses. On 31 probe terms (punctuation, emails, dates, CJK, Hangul, Arabic, curly quotes) they gave the same words as `_analyze`. A term counts as one word only when:

- the word holds only letters, digits, combining marks (a decomposed `é`), ASCII punctuation and `’`;
- nothing but ASCII punctuation surrounds the word;
- the word fits in one token (at most 255 UTF-16 units).

Cases where the tokenizer reads the term differently stay out: an emoji next to the word or joined into it (the tokenizer keeps it as a token), and a Thai, Lao, Khmer or Myanmar run (one token to the tokenizer, many words to UAX #29). Such terms, like `「q3」` (one token inside non-ASCII brackets), keep today's query.

| term | content (`child_content_query`) | names and other fields (`create_query`) |
| --- | --- | --- |
| one word of 3+ characters (`con.`, `naï`, `o'brien`, `node.js`) | `match_bool_prefix` of the word: uncapped | same |
| one word under 3 characters (`c++` is the word `c`, `#go`) | `match_phrase`: exact | unchanged: capped `match_phrase_prefix` |
| several words (`e-mail`, `東京タワー`) | unchanged: `match_phrase` under 3 typed characters, else capped `match_phrase_prefix` | unchanged |
| `exact`, or a quoted phrase | unchanged: `match_phrase` | unchanged |

- `match_bool_prefix` gets the word, not the term. It reads a last token followed by other characters as finished, so `match_bool_prefix("con.")` is the term query `con` (checked with `_validate/query?explain`).
- `c++`: the short-term rule exists because short prefixes expand to too many terms, so it now judges the word that expands. `c++`, `C#` and `#go` match their word exactly (`c`, `go`) instead of every word starting with it. That applies to one-word content terms only.

## How it was found

_not recorded_

## Prevention

- `crates/opensearch_client/tests/content_search` is split into `main.rs`, `fixtures.rs` and `oracle.rs`, since the file passed 1,000 lines. It now also runs name searches over documents and calls. The crowd's names hold its 3,000 `con…` words, and its oracle restates the name rule: every term a phrase prefix of the name, no short-term rule. The content oracle judges a term by its analyzed tokens.
- The content oracle reads a term as one word only when the analyzer gives one token with nothing but ASCII punctuation outside its offsets, and checks `「q3」` against that.
- Two new fixtures hold `con` only in the name and only in the content, so name search can't pass by searching content.
- The test refuses a cluster holding documents it did not write, before writing or deleting anything.
- The punctuated and non-ASCII test (`con.`, `c++`, `naï`) is no longer ignored.
- What stays capped by decision is a new `#[ignore = "known bug: ..."]` test: `auto-con`, a two-word term whose last word is crowded, and the name prefix `co`.
- Query shape unit tests cover `con.`, `c++`, `#go`, `e-mail`, an emoji, a 256-character word, and a two-character name prefix.

## Prior art

_not recorded_
