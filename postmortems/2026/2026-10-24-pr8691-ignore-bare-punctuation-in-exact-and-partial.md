---
pr: 8691
title: "fix(search): ignore bare punctuation in exact and partial search terms"
date: 2026-10-24
area: "search"
crates:
  - "search_service"
paths:
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/channel.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/terms.rs"
  - "crates/search_service/src/api/search/terms/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): ignore bare punctuation in exact and partial search terms

[#8691](https://github.com/macro-inc/macro/pull/8691), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

A search that contains a standalone punctuation word finds nothing. On dev, "OOO - therapy" found 0 of Gab's events while "OOO therapy" found them, and "11am - 11:30am" and "ux invite @ Sat" (pieces of pasted Outlook titles) found nothing either. Search splits the query on whitespace and ANDs one `match_phrase_prefix` (or `match_phrase`) clause per word. The indexed text fields use the standard tokenizer, which analyzes `-`, `@`, `&`, `—` and similar to no tokens. A match clause with no tokens matches no document, so the whole search came back empty. I reproduced this on OpenSearch 3.5 with the calendar index's `name` mapping. It affects every OpenSearch-backed type in unified search (the calendar search, the Search view and the `@` menu all go through it) and the channel-only endpoint.

The task started as "calendar events missing from search". The events originally reported were throwaway events deleted before the search ran. Searching each of Gab's 62 recent dev events by its full title found 58; the other 4 were this bug.

## Fix

- `terms::drop_wordless_terms` removes terms with no letter or digit from exact and partial queries, after whitespace splitting and before the term limit. Unified search and channel search both call it.
- Regexp and query-string input keep every term, because punctuation is syntax there.
- A query made only of such terms is left unchanged, so it still returns nothing instead of becoming an empty query.
- Punctuation inside a word is untouched: `[jackson]`, `(Orillia)`, `fold-in` and `@gab` already matched.
- `search_service/AGENTS.md` gains a gotcha about ANDed terms that analyze to nothing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
