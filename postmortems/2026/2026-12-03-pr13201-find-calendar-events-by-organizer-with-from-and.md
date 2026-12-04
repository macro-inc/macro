---
pr: 13201
title: "fix(search): find calendar events by organizer with from: and author:"
date: 2026-12-03
area: "search"
crates:
  - "docs"
  - "opensearch_client"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-highlight.test.ts"
  - "apps/web/src/features/universal-input/core/search.ts"
  - "crates/opensearch_client/src/search/calendar_events.rs"
  - "crates/opensearch_client/src/search/calendar_events/test.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/src/upsert/calendar_event.rs"
  - "crates/opensearch_client/src/upsert/test.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/domain/operator_names.rs"
  - "crates/search_service/src/domain/operator_names/test.rs"
  - "crates/search_service/src/outbound/operator_names.rs"
  - "crates/search_service/src/outbound/operator_names/test.rs"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): find calendar events by organizer with from: and author:

[#13201](https://github.com/macro-inc/macro/pull/13201), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Beside a calendar type (`type:calendar`, `type:event`, `type:meeting` and their plurals), `from:` and `author:` found nothing, and nothing said why. `from:` applied only to channels, calls and email, and `author:` only to documents and tasks. Next to a calendar type, both stayed plain words matched against event titles, and the Search field drew them as plain text.

On dev, for an account with 498 events in scope, each of these returned 0 events:

- `type:calendar from:me`
- `type:meeting from:me`
- `author:me type:event`
- `type:calendar from:<an organizer's address>`

`from:me` alone returned messages and calls, but no events.

## Fix

On a calendar event, `from:` and `author:` both name who organized it, by address.

```
type:meeting from:me
  read_search_operators   from: reaches CALENDAR -> an organizer group
  operator names          me -> addresses of the caller's own inboxes (one email_links read)
  calendar event filter   organizer_email in { those addresses, lowercased }
  no words                list the organizer's events (no title clause)
```

What each value means:

- **An address** stays itself.
- **A person's name** becomes the addresses of the people it resolves to.
- **`me`** becomes every address of the caller's own connected inboxes, the way Mail reads `from:me`. Inboxes delegated to the caller are not theirs and are left out.

An organizer with no word lists their events, the way a sender alone lists messages. The web mirror reads the same rules, so the Search field marks these operators and sends the search instead of holding it for a word.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operators.test.ts`
- `apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-highlight.test.ts`

## Prior art

_not recorded_
