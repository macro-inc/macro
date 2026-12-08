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
source: enriched
---

# fix(auth): stop queueing harness requests on their token's row lock

[#8915](https://github.com/macro-inc/macro/pull/8915), merged 2026-10-27.

## Symptom

Harness-authenticated requests queued on token writes during a database stall, exhausting pool capacity and causing unrelated HTTP timeouts.

## Root cause

Each request updated `harness_tokens.last_used_at` synchronously. Concurrent writes for one token waited on its row lock while holding connections.

## Fix

In `pg_harness_authorization.rs`, the timestamp write is limited to stale rows and skips locked rows. A request using an already-current or locked token does not wait for the timestamp update.

## How it was found

Production database and HTTP timings showed token-lock waits and request timeouts during the stall.

## Prevention

`pg_harness_authorization/test.rs` covers throttling and a concurrent token row lock.

## Prior art

None found.
