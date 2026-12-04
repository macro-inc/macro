---
pr: 13742
title: "fix(search): read a term typed in quotes as text to find"
date: 2026-12-04
area: "search"
crates:
  - "search_service"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/channel/Channel/channel-find-query.test.ts"
  - "apps/web/src/features/command/core/default-result-index.ts"
  - "apps/web/src/features/command/core/universal-input-mode.ts"
  - "apps/web/src/features/command/mobile/search-starters.test.ts"
  - "apps/web/src/features/command/mobile/search-starters.ts"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/search/email-search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.ts"
  - "apps/web/src/features/universal-input/core/search.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/email_operators.rs"
  - "crates/search_service/src/api/search/email_operators/test.rs"
  - "crates/search_service/src/api/search/email_operators/typed_operators.json"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/terms.rs"
  - "crates/search_service/src/api/search/terms/test.rs"
  - "docs/agent-guide/search.md"
  - "postmortems/2026/2026-12-04-pr13742-read-a-term-typed-in-quotes-as-text-to-find.md"
severity: user-facing
source: written
---

# fix(search): read a term typed in quotes as text to find

[#13742](https://github.com/macro-inc/macro/pull/13742).

## Symptom

Quotes did not make an operator or a minus word text to find. In Search,
`launch "from:me"` drew "from:me" as an operator and searched as
`launch from:me`, `"type:doc" launch` listed only files, and
`launch "-plan"` left out "plan", while `"-plan"` alone asked for a word
to search for. Mail's field drew `"is:unread"` as an operator, and a
channel's find bar read `"from:me" tea` as "tea" from the viewer's
messages.

## Root cause

The term splitters drop phrase quotes before any reader sees a term
(`split_search_terms`, and `split_operator_terms` but for a quoted
`OR`; `splitSearchTerms` and `readerTerm` on the web; Mail's
`readToken`), so a quoted `"from:me"` reached the operator readers, Mail's
reader and the minus as `from:me`. #13711 kept the quotes for `OR` alone.

## Fix

`split_operator_terms` (`splitOperatorTerms`) keeps the quotes on every
term typed in quotes from its start (`TypedTerm::is_quoted`), not only on
`OR`. Both operator readers and the minus pass over it, and the search takes
the quotes off after them (`as_searched` in `limited_terms`). The web
reads the same way in the field's marks, sent words, highlights, find bar,
Command K and phone starters, and Mail's reader reads a token opening with a
quote as text. A quote after an operator's name or a minus
(`tag:"team offsite"`, `-"team lunch"`) still holds its value or phrase.

## How it was found

Dev verification of an earlier Search fix: typed searches with quoted
operators and minus words were read as syntax.

## Prevention

Shared fixture rows (`typed_operators.json` for Search and Mail) pin quoted
operators, curly quotes and a quoted minus as text for the service and the
web. A `read_query` test covers the whole service pipeline, and web tests
cover the field's marks, a quoted minus alone and the channel find bar. All
of them fail on the previous code.

## Prior art

- [#13711](https://github.com/macro-inc/macro/pull/13711): the same root cause for `OR`; it added `split_operator_terms` and `as_searched` for a quoted `OR` alone, which this extends to every quoted term.
- [#12001](https://github.com/macro-inc/macro/pull/12001): quote recognition lives in several readers (service splitter, web Search, Mail, find bar), so curly quotes go through `is_phrase_quote` in each new check.
- [#13350](https://github.com/macro-inc/macro/pull/13350): Command K's `universal-input-mode` tokenises operators itself; a quoted operator must not count as one there either.
- [#4355](https://github.com/macro-inc/macro/pull/4355): a fully quoted term is searched exactly, which still holds for a quoted operator.
