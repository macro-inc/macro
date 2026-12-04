---
pr: 13014
title: "fix(search): page through merged results without repeating or losing one"
date: 2026-12-02
area: "search"
crates:
  - "opensearch_client"
  - "search_service"
paths:
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/search/channels.rs"
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/tests/content_search/cursor_ties.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test/paging.rs"
severity: user-facing
source: backfilled
---

# fix(search): page through merged results without repeating or losing one

[#13014](https://github.com/macro-inc/macro/pull/13014), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Search merges four sources into one page: chat names, channel names, content and CRM. Each source then resumes after the last of its own hits on that page. Three gaps let a client paging with the returned cursor see a result twice, never see it, or start over:

- **Tie order.** The merge broke time ties by entity id descending, while content sorts them ascending, then by message id. A source's last hit on the page was then not the last its own order reached. Its next page repeated a result or skipped one.
- **Page cut.** The page kept every hit of an entity already on it, even one sitting after a result the page cut. A channel's later message then moved content's cursor past the cut result for good. Three entities interleaving at a page edge are enough, so a search over busy channels could lose results often.
- **Missing time.** An email without a sent time carried no time on its hit, though the sort places it by its updated time. A page ending on it minted its cursor at the current time (or no cursor, through the merge), and the next page started over from the top.

## Fix

```
sources (each in its own sort order)
  chat names | channel names | content | CRM
        \           |            |       /
   stable sort by time alone (no time last)
        -> ties keep each source's own order
   take hits until the first hit of the first entity past page_size
        -> the page is a prefix; nothing after the cut is kept
   each source resumes after its last hit on the page,
   or where its own search left off when the page kept them all
```

A document's chunks share its time and id, so they stay together and still count as one entity of the page budget.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/opensearch_client/tests/content_search/cursor_ties.rs`

## Prior art

_not recorded_
