---
pr: 13711
title: "fix(search): keep a quoted OR a word, and drop OR in agents' channel name search"
date: 2026-12-04
area: "search"
crates:
  - "search_service"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/channel/Channel/channel-find-query.test.ts"
  - "apps/web/src/features/channel/Channel/channel-find-query.ts"
  - "apps/web/src/features/command/mobile/search-starters.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.ts"
  - "apps/web/src/features/universal-input/core/search.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/channel.rs"
  - "crates/search_service/src/api/search/channel/test.rs"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/terms.rs"
  - "crates/search_service/src/api/search/terms/test.rs"
  - "docs/agent-guide/search.md"
severity: user-facing
source: written
---

# fix(search): keep a quoted OR a word, and drop OR in agents' channel name search

[#13711](https://github.com/macro-inc/macro/pull/13711).

## Symptom

Quoting `OR` did not make it a search word: `launch "OR" plan` found the same
78 items as `launch plan`, and `type:doc "OR"` was refused like `type:doc`
alone. Separately, an agent's channel search (`/search/channel/name`) for
`launch or plan` found no channel, because every channel name had to hold
the word "or", while channel names in Search drop it.

## Root cause

`split_search_terms` (and the web's `splitSearchTerms`) strips phrase quotes
before the operator reader sees the terms, so `"OR"` reached
`read_search_operators` as `OR` and was dropped like the `OR` that joins
nothing. Channel names in Search dropped `OR` in `channel_name_search_term`,
which split the name term on whitespace and could not tell a quoted one
either, and the agents' endpoint passed the query to the name search without
that step at all.

## Fix

A sibling splitter, `split_operator_terms` (`splitOperatorTerms` on the web),
keeps the quotes on an `OR` typed in quotes, so the reader takes it for a
word and joins nothing with it, then hands it back without them
(`as_searched`). Splitter callers that read no operators are unchanged.
`channel_name_search_term` now works on terms as typed (`typed_terms`) and
drops only an unquoted `OR`, and `/search/channel/name` runs it before the
name search. The web reads `OR` that joins from the token as typed, so the
field, names text and phone name search keep a quoted one.

## How it was found

Code reading while fixing how Search reads `OR` between words.

## Prevention

Shared fixture rows (`typed_operators.json`) pin a quoted `OR` for both
readers. Splitter, channel-name and /search name-term tests, and a seeded
database test of the agents' channel name search, fail on the previous code.

## Prior art

- [#13495](https://github.com/macro-inc/macro/pull/13495): introduced dropping an `OR` that joins nothing and put it back for name phrases; it left the agents' channel name endpoint and a quoted `OR` out.
- [#13358](https://github.com/macro-inc/macro/pull/13358), [#13372](https://github.com/macro-inc/macro/pull/13372): Mail's reader kept `OR` as text until fixed twice; each reader of `OR` needs the change, including per-endpoint term builders.
- [#12001](https://github.com/macro-inc/macro/pull/12001): quote handling lives in the splitter and its web mirror; a quote change touches both.
- [#12245](https://github.com/macro-inc/macro/pull/12245), [#12229](https://github.com/macro-inc/macro/pull/12229): once the splitter strips quotes nothing downstream can tell a quoted value apart, so the quoting has to be kept in the term the reader gets.
