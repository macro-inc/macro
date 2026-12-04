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
source: enriched
---

# fix(search): find mail by an address typed beside a word

[#12018](https://github.com/macro-inc/macro/pull/12018), merged 2026-11-24.

## Symptom

Mail search returned no results when an address or domain was typed alongside a text term, even if both matched the same message.

## Root cause

The email query required every term in the address fields or every term in the text fields, so a match distributed between those groups was lost.

## Fix

Split address-like terms out in `emails::terms::term_groups` and match each independently of the text group. Require all groups to match.

## How it was found

_not recorded_

## Prevention

Cover mixed addresses and text in `crates/opensearch_client/src/search/emails/test.rs` and `tests/content_search/email_operators.rs`.

## Prior art

None found.
