---
pr: 13358
title: "fix(search): find mail from either of two senders joined by OR"
date: 2026-12-03
area: "search"
crates:
  - "docs"
  - "opensearch_client"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "crates/opensearch_client/tests/content_search/email_operators.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/filter.rs"
  - "crates/search_service/src/api/search/simple/filter/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "docs/agent-guide/search.md"
  - "packages/sdk/src/entities/search/namespace.ts"
severity: user-facing
source: backfilled
---

# fix(search): find mail from either of two senders joined by OR

[#13358](https://github.com/macro-inc/macro/pull/13358), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

In Search, a `from:` of two senders joined by `OR` found nothing beside `type:email` or a mail-only operator such as `newer_than:`: `from:ana@example.com OR from:me type:email launch` returned no results while each sender alone found their mail. Without a type, the same `from:` found channel messages, calls and events by either sender, but no mail.

The unified operator reader left email out for any `from:` with more than one value. When the rest of the query reached only email, the group stayed as text for Mail's own operators. Those have no `OR`: they required mail from both senders at once and kept `OR` as a word every message had to contain.

## Fix

A `from:` whose values are `me` and addresses, joined by `OR`, becomes one sender group: mail from any of them meets it. The reader records each group as a `MailFrom` (`TypedConditions::mail_from`). The email search resolves the groups once it knows the caller's own inbox addresses:

```
from:ana@example.com OR from:me      from:me / -from:me (Search's or Mail's)
              │                                  │
   MailFrom { me, [ana@example.com] }      from_me: Some(true | false)
              │                                  │
              └──────────── email_search ────────┘
                  me → the caller's own inbox addresses
                  every group must hold: keep the senders all of them name
                  from:me keeps the caller's own addresses, -from:me drops them
                  → EmailSenderCondition { addresses } or no mail
```

The groups are resolved there, not while the operators are read. That way the caller's own address typed out and `me` name the same sender across groups, and `-from:me` beside `from:ana@example.com OR from:me` still keeps Ana's mail.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operators.test.ts`
- `crates/opensearch_client/tests/content_search/email_operators.rs`

## Prior art

_not recorded_
