---
pr: 13372
title: "fix(search): leave out each sender joined by OR in a mail search"
date: 2026-12-03
area: "search"
crates:
  - "docs"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): leave out each sender joined by OR in a mail search

[#13372](https://github.com/macro-inc/macro/pull/13372), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

In Search, `type:email -from:ana@example.com OR -from:me launch` dropped mail that didn't contain the word "or". The same query without `type:email` worked. Beside an email-only search (`type:email`, or a mail-only operator such as `newer_than:`), a `-from:` joined by `OR` stayed with Mail's own operators. They read each `-from:` on its own and kept `OR` as a word every message had to contain.

## Fix

- `search_operators.rs`: `Group::leaves_out_senders` identifies a `-from:` of more than one sender. `reads_mail_senders` now reads it beside email alone, as #13358 did for a joined `from:`. Its senders then go through the existing minus path: `-from:me` excludes the caller's own inboxes, and an address or name excludes that sender, as Mail's `-from:` does. A request that reaches only email, which is what Mail's own field sends, keeps Mail's reading.
- Web `search-operators.ts` mirrors the reading, so the field draws the group as Search's operator beside `type:email`. An operators-only query still sends its text.
- The names in such a group now count toward the five-name cap, as every name Search reads does, so six or more distinct names there are refused with a 400. Before, the query ran but matched only mail containing the word "or".
- The shared `typed_operators.json` fixture pins both sides: addresses and `me`, a name, the group with no word, and a single `-from:` that stays Mail's.
- Docs: the customer Search page says the `OR` form works beside `type:email`. The agent guide and `crates/search_service/AGENTS.md` describe the reading. The agent guide's line saying `-from:` always keeps Mail's meaning was out of date and is corrected.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operators.test.ts`

## Prior art

_not recorded_
