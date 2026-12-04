---
pr: 12529
title: "fix(search): page thread reindexes by message key and resume retries"
date: 2026-12-01
area: "search"
crates:
  - "email_db_client"
  - "search_processing_service"
paths:
  - ".sqlx/query-28d615d0f340256a9934e79d97e5bec684145fde33b80483ffa3cbc1e599153d.json"
  - "crates/email_db_client/src/messages/get_parsed_search.rs"
  - "crates/email_db_client/src/messages/test.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/domain/email_index.rs"
  - "services/search_processing_service/src/domain/email_index/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/email/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/property.rs"
  - "services/search_processing_service/src/outbound/email_index_source.rs"
  - "services/search_processing_service/src/outbound/email_thread_leases/test.rs"
  - "services/search_processing_service/src/outbound/property_search_indexer.rs"
  - "services/search_processing_service/src/process/properties.rs"
  - "services/search_processing_service/src/process/properties/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): page thread reindexes by message key and resume retries

[#12529](https://github.com/macro-inc/macro/pull/12529), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Reindexing one email thread read its messages 100 at a time, newest first, by `OFFSET`. Two ways that left messages out of search, both found in review of the write fence (#12088) and both older than it:

- **A change during the scan skips messages.** The email service changes a thread without the reindex's lease. A message deleted or moved out between two pages shifts every later row back one, and the next page starts past a message it never wrote. The reindex still reports success. Equal dates (and every undated message) made it worse: an `ORDER BY` that is not a total order lets a row change pages from one statement to the next.
- **A retry starts over.** Every attempt of a failed reindex started again from the first page. Since #12088's lease renewal, length alone no longer fails an attempt, but a thread whose attempts each fail partway repeats its leading pages and never writes the rest.

Threads over 100 messages are rare (Gmail caps a conversation at 100; Outlook conversations have no cap), so this is uncommon today, but each case loses messages silently.

On a private OpenSearch with local Postgres, a 1,000-message thread reindexed while the email service deleted its newest message every 5 ms (77 to 138 deletes during each scan, three runs per tree):

| | Messages still in the thread but missing from the index |
| --- | --- |
| main | 95, 74, 95 |
| this branch | 0, 0, 0 |

## Fix

```
before:  page n = ORDER BY internal_date_ts DESC NULLS LAST  OFFSET 100·n
         a delete before page n moves row 100·n+1 to 100·n, and page n skips it

after:   page n = WHERE (date, id) < (last key of page n-1)
         ORDER BY date DESC, id DESC      -- date = COALESCE(internal_date_ts, created_at)
         a delete or insert before the cursor moves nothing after it

attempt 1:  page 1 ok   page 2 ok   page 3 fails ──┐
                               resume = page 2's last key
attempt 2:                         page 3 ok   page 4 ok   short page → done
```

The lease and version rules of #12088 are unchanged. Going on from a resume point is safe under the fence: every change to a page already written has a writer of its own after it (its own event, under a later lease).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
