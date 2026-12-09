---
pr: 13495
title: "fix(search): never search or mark an OR between words"
date: 2026-12-04
area: "search"
crates:
  - "search_service"
  - "web"
  - "docs"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/channel/Channel/channel-find-query.test.ts"
  - "apps/web/src/features/channel/Channel/channel-find-query.ts"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.test.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/email_operators.rs"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "docs/agent-guide/search.md"
severity: user-facing
source: written
---

# fix(search): never search or mark an OR between words

[#13495](https://github.com/macro-inc/macro/pull/13495), merged 2026-12-04.

## Symptom

Search marked the word "or" from a query in its results: inside a mail row's
sender (`cloudflare-w[or]kers-and-pages[bot]`) and in snippets ("and/or"),
for queries with `OR` between plain words or beside Mail's operators.

## Root cause

Two places treated `OR` as a word. The web marked a mail row's sender with
every whitespace-split word of the query, operators and `OR` included. The
search service's operator reader dropped an `OR` only beside one of its own
operators, so an `OR` between plain words or beside Mail's operators stayed a
required term, and OpenSearch highlighted it.

## Fix

The service drops every `OR` that joins nothing while an operator (Mail's
included) or another word to find is left; a lone `OR`, or one beside minus
words only, is still searched. The web reader mirrors the rule, and the
sender is marked only with the words the reader leaves to search. Searches
that match a phrase (find in a channel, chat and company names) put back the
`OR` that stood between two words; channel names, matched word by word, drop
it. Text sent beside operators bound by id leaves out an `OR` the service
would otherwise read as its only word.

## How it was found

A report of a mail row in Search highlighting "or" in its sender; reproduced
on dev, where `cloudflare or webhook` returned the same results as
`cloudflare webhook` with "or" highlighted in their snippets.

## Prevention

Shared fixture rows in `typed_operators.json`, read by both the service and
web readers, pin where `OR` is dropped or kept. Service tests cover the name
and channel terms; web tests cover `searchedWords`, the sender marks, find in
a channel, phone name results and bound operators.

## Prior art

- [#2604](https://github.com/macro-inc/macro/pull/2604) postmortems/2026/2026-04-15-pr2604-highlight-correct-term-in-sender-name-for-contact.md: the sender marks came from splitting a raw string on whitespace; mark with the terms the search reads instead.
- [#13358](https://github.com/macro-inc/macro/pull/13358) postmortems/2026/2026-12-03-pr13358-find-mail-from-either-of-two-senders-joined-by-or.md: Mail's reader kept an `OR` between senders as text; each reader must drop the `OR` it doesn't join.
- [#13372](https://github.com/macro-inc/macro/pull/13372) postmortems/2026/2026-12-03-pr13372-leave-out-each-sender-joined-by-or-in-a-mail.md: the same gap for minus senders joined by `OR`.

Pattern: `OR` handling lives in two readers (Search's and Mail's) plus the web mirror, and a rule fixed in one has repeatedly been missed in another.
