---
pr: 8915
title: "fix(auth): stop queueing harness requests on their token's row lock"
date: 2026-10-27
area: "auth"
crates:
  - "macro_authorization"
paths:
  - ".sqlx/query-42f75f261b91698eb160964f5d5ba56c19602fb2c113bde6d00ecf62ee87812d.json"
  - ".sqlx/query-66c2f489de73168edfd5f8d914d43721e763b29dd24efbd66562a30ed94bcc62.json"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/macro_authorization/src/outbound/pg_harness_authorization.rs"
  - "crates/macro_authorization/src/outbound/pg_harness_authorization/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): stop queueing harness requests on their token's row lock

[#8915](https://github.com/macro-inc/macro/pull/8915), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Before serving any harness-authenticated request, `cloud-storage-service` and
`agent-harness-service` run `UPDATE harness_tokens SET last_used_at = now()`.
Production runs 25–28 of these a second around the clock, including weekends,
across about 155 tokens: roughly 2.2 million writes a day. Requests with the
same token queue on its row lock, each holding a pool connection while it waits.

During the 2026-10-27 database stall, commits on the primary slowed and that
queue grew:

- **Queue:** from 14:57 to 15:05 UTC, 15 or more requests waited on one token's
  row for up to about 7 minutes each.
- **DB time:** the statement accounted for about 16,000 s of database time in the
  hour, against 2 s in the same hour the day before.
- **Impact:** the waiting requests held connections the rest of
  `cloud-storage-service` needed. Its HTTP p95 reached 30 s, and unrelated
  endpoints timed out at exactly 30 s.

## Fix

```sql
UPDATE harness_tokens SET last_used_at = now()
WHERE id = (
    SELECT id FROM harness_tokens
    WHERE id = $1
      AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')
    FOR UPDATE SKIP LOCKED
)
```

- **Throttle:** a timestamp less than a minute old is left alone, so a token
  costs at most about one write a minute instead of one per request: at most
  about 2.6 writes a second across all current tokens instead of 25–28.
- **No waiting:** when another request is already updating the row,
  `SKIP LOCKED` skips it instead of waiting, so authentication never waits on
  this write.
- **Precision:** `last_used_at` becomes accurate to about a minute.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
