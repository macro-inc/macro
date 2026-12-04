---
pr: 12578
title: "fix(search): read from: and in: for channels in every search"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "models_search"
  - "opensearch_client"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "apps/web/src/features/email-view/search/email-search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/queries/embedded-search.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/lib/service-clients/service-search/generated/models/unifiedSearchRequest.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/models_search/src/unified.rs"
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/email_operators.rs"
  - "crates/search_service/src/api/search/email_operators/test.rs"
  - "crates/search_service/src/api/search/email_operators/typed_operators.json"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/filter.rs"
  - "crates/search_service/src/api/search/simple/filter/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/search.md"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "packages/sdk/src/entities/search/namespace.ts"
severity: user-facing
source: backfilled
---

# fix(search): read from: and in: for channels in every search

[#12578](https://github.com/macro-inc/macro/pull/12578), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

In the Search view, `from:<a teammate's address> in:#<channel> test` found nothing while that teammate's "test" message was in the channel, and `in:<channel>` without the `#` searched only mail. The service read `from:` as a channel sender only beside a `type:` that left email out; anywhere else the email operators took it and made the whole search email-only. Beside `in:#`, which keeps the search to channels, the email operators never ran, so `from:` stayed a plain word (and wasn't highlighted). `in:` without a `#` was always a Mail label.

## Fix

`from:` now means who sent it, on every kind that has a sender, in one search. `in:<name>` means the channel called that and the Mail label of that name. Each kind gets its own filter:

```
from:ana@example.com in:launch test
  channel messages  sender_ids = [macro|ana@example.com]   channel_ids = channels named "launch"
  call segments     speaker_ids = [macro|ana@example.com]  channel_ids = channels named "launch"
  email             From = "ana@example.com"               label = "launch"
  docs, tasks, …    left out (no sender)
```

The search operators read both whenever the request reaches channels or calls and the other operators leave them (`read_search_operators`). Elsewhere they stay Mail's, which the email operators read, so Mail's own field is unchanged. The web reader (`next-soup/core/search-operators.ts`) mirrors the service rule for rule from the shared fixture `search_operators/typed_operators.json`, so highlighting and suggestions say what the service reads.

`from:me` on email is now mail from any of the searcher's own inboxes (Gmail's meaning), in the shared email reader, so Mail's field gets it too. Before, it was a prefix match on the word "me" in the sender's name. `email_search` resolves the caller's own inbox addresses, and the email query keeps mail whose sender's address is one of them exactly (`EmailSenderCondition`, one `terms` clause on the lowercased `sender` keyword). Mail's typed `from:<address>` also matches the address's segments and the display name; an own address does neither, so an address that only contains it never passes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operator-completions.test.ts`
- `apps/web/src/features/next-soup/core/search-operator-filters.test.ts`
- `apps/web/src/features/next-soup/core/search-operators.test.ts`

## Prior art

_not recorded_
