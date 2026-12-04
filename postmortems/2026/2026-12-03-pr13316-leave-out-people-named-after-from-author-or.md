---
pr: 13316
title: "fix(search): leave out people named after -from:, -author: or -assignee:"
date: 2026-12-03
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
  - "apps/web/src/features/channel/Channel/channel-find-query.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/universal-input/core/search.test.ts"
  - "apps/web/src/features/universal-input/core/search.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/unifiedSearchRequest.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/models_search/src/unified.rs"
  - "crates/opensearch_client/src/search/calendar_events.rs"
  - "crates/opensearch_client/src/search/calendar_events/test.rs"
  - "crates/opensearch_client/src/search/call_records.rs"
  - "crates/opensearch_client/src/search/call_records/test.rs"
  - "crates/opensearch_client/src/search/channels.rs"
  - "crates/opensearch_client/src/search/channels/test.rs"
  - "crates/opensearch_client/src/search/documents.rs"
  - "crates/opensearch_client/src/search/documents/test.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "crates/opensearch_client/tests/content_search/calendar_organizers.rs"
  - "crates/opensearch_client/tests/content_search/channel_senders.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
severity: user-facing
source: backfilled
---

# fix(search): leave out people named after -from:, -author: or -assignee:

[#13316](https://github.com/macro-inc/macro/pull/13316), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The unified search read a minus before `from:`, `author:` or `assignee:` as a word to leave out. No item holds the text `from:me`, so the minus left nothing out. `-from:me type:calendar sync` listed the same 8 events as `type:calendar sync`, including the 2 the searcher organized. `-from:me type:calendar` with no other word was refused for want of a word. `-author:me type:doc plan` listed all 79 documents, the searcher's own 63 among them. With no type, Mail's reader took `-from:me` and narrowed the whole search to mail. The Search field drew the token as plain text and waited for a word beside it. Mail's own field already reads `-from:` as leaving a sender out. This change applies that rule to every kind the operator reaches.

One dev account's searches, built with this branch's OpenSearch builder over that account's scope and checked against the dev database:

| Search | Before | After |
| --- | --- | --- |
| `-from:me type:calendar sync` | 8 events, 2 of them own | 6 = 8 − 2, none own |
| `-from:me type:calendar` | refused (400) | 334 = 498 in scope − 164 own |
| `-from:me type:channel test` | 1,075 messages, 52 own | 1,023 = 1,075 − 52, none own |
| `-from:me type:channel` | refused (400) | 6,633 = 7,453 − 820 own |
| `-from:me type:call test` | 15 calls | 14, none matched by an own segment; the call left out matched only by its name, as with `from:` |
| `-from:me type:call` | refused (400) | 82 calls, none of their 490 matched segments own |

Each of these OpenSearch requests took 40 ms or less (median of three).

## Fix

```
"-from:me type:calendar sync"
  operator(): one leading minus before from:/author:/assignee: → Group { exclude: true }
  narrows the kinds as from:me does (here: calendar), counts toward no SpeakersDontCombine
  leave_out_people → LeftOut { senders, owners, assignees, organizers, organizer_calendars }
  lane turn: names resolve, leave_out_names adds named people and, for me,
             own inbox addresses + group calendars the caller made events on
  per-kind args: excluded_sender_ids, excluded_speaker_ids, excluded_owner_ids,
                 excluded_property_filters, excluded_organizer_emails/_calendars
  builders: must_not of the same clause the operator without the minus filters on
```

A minus operator is the same operator with a different polarity. It reads wherever the operator without it reads, and narrows the kinds the same way. It leaves out exactly the items that operator would keep. So `-from:me` beside a calendar type covers the searcher's own addresses and the events they made on a Google group calendar, as `from:me` does. On mail it reuses Mail's `-from:` (`from_me: Some(false)` or an excluded sender text condition).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/channel-find-query.test.ts`
- `apps/web/src/features/next-soup/core/search-operator-completions.test.ts`
- `apps/web/src/features/next-soup/core/search-operator-filters.test.ts`
- `apps/web/src/features/next-soup/core/search-operators.test.ts`
- `apps/web/src/features/universal-input/core/search.test.ts`
- `crates/opensearch_client/tests/content_search/calendar_organizers.rs`
- `crates/opensearch_client/tests/content_search/channel_senders.rs`

## Prior art

_not recorded_
