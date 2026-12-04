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
source: backfilled
---

# fix(search): find mail holding a hyphenated word in email search

[#11999](https://github.com/macro-inc/macro/pull/11999), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Typing a hyphenated word into Mail search (`follow-up`, `re-org`, `e-mail`, a name like `Mary-Jane`) found nothing, even in mail whose subject or body holds that exact word. So did typing `follow-` on the way to it, or pasting a reply subject that starts `Re:`. Email text terms go into one `simple_query_string` as a prefix (`follow-up*`, `follow-*`, `Re:*`), and a prefix there is not analyzed: it looks for one token `follow-up`, while the index holds `follow` and `up`. A left-out word (`-follow-up`) failed the same way and left nothing out. Document, chat, call and channel search already match these words, because they build each term with the shared `create_query`.

## Fix

- A partial email term of several words matches them adjacent in one text field, the last as a prefix (`follow-u` finds `follow-up`), the way document and channel search match it. It applies to plain search words, `-word`, and the typed `subject:`, `from:`, `to:`, `cc:` and `bcc:` conditions, which reuse the same clause. It also fixes CJK terms of three or more characters and terms like `AT&T`, which matched nothing before.
- A partial term of one word with punctuation around it matches by that word alone: `follow-` and `(lunch)` as a prefix, `Re:` and `c++` as the whole words `re` and `c`. Document search does the same.
- In a search of several kinds, a partial minus word such as `-lunch` now matches mail holding `lunch` in its text, as it already matches documents. Before, the email text clause read it as NOT. A search of email alone is unchanged: there `-lunch` is a left-out word. `exact` matching and the address fields still read the raw term, as before.
- Single words, terms under three characters, quoted phrases, addresses, the address fields, and `exact` and `regexp` matching build the same query as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/opensearch_client/tests/content_search/email_operators.rs`

## Prior art

_not recorded_
