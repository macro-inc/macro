---
pr: 12018
title: "fix(search): find mail by an address typed beside a word"
date: 2026-11-24
area: "search"
crates:
  - "opensearch_client"
paths:
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/search/emails/terms.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/tests/content_search/email_operators.rs"
severity: user-facing
source: backfilled
---

# fix(search): find mail by an address typed beside a word

[#12018](https://github.com/macro-inc/macro/pull/12018), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

An email address typed beside a word finds nothing in Mail, even where a message holds both. The address alone finds the mail, and so does the word.

Email search required every term in the address fields, or every term in the text fields. Only the address fields hold a full address and only the text fields hold a word of the subject or body, so the two together matched neither group. A domain beside a word failed the same way, and so did two addresses beside a word.

## Fix

```
before   (address fields: every term)  OR  (text fields: every term)

after    for each address or domain:  (address fields) OR (text fields)
         and for the words together:  (address fields: every word) OR (text fields: every word)
```

An address or a domain matches apart from the words beside it, and all of them must match. Each group is the query a search of those terms alone builds.

The rule follows two neighbours. A typed `from:` or `to:` is required beside the words, each in its own fields. A document search keeps its groups apart: every word in the name, or every word in the content.

## How it was found

_not recorded_

## Prevention

`an_address_beside_a_word_finds_the_mail_that_holds_both` in `email_operators.rs` runs against a real OpenSearch, in partial and exact matching: an address, a domain and two addresses beside words and phrases, terms no message holds together, words the analyzer drops, and a word of every address beside a word of the text. It fails on main, and on a version that matches every term on its own. The term-cap test runs every shape of term beside an address too, up to the cap.

## Prior art

_not recorded_
