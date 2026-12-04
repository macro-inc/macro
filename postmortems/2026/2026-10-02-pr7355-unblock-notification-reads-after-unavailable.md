---
pr: 7355
title: "fix(email): unblock notification reads after unavailable archive replies"
date: 2026-10-02
area: "email"
crates:
  - "graphql_email"
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "crates/graphql_email/src/mutation.rs"
  - "crates/graphql_email/src/mutation/test.rs"
  - "crates/graphql_email/src/mutation/test/archive.rs"
severity: user-facing
source: backfilled
---

# fix(email): unblock notification reads after unavailable archive replies

[#7355](https://github.com/macro-inc/macro/pull/7355), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Archiving a thread whose messages are in Trash can commit successfully, then fail to reload its response because the All Mail projection excludes it. That missing result was marked retryable indefinitely, blocking the shared durable mutation queue and leaving unrelated notification reads unsynced. In the affected browser, the archive had retried 411 times with 574 writes queued; unread dots cleared optimistically and returned after refresh.

Return terminal `NOT_FOUND` when the post-write lookup completes with no thread. Actual lookup errors remain retryable. The existing queue can then settle the blocked archive and advance to subsequent writes without clearing browser storage. Draft-specific retry handling is preserved. Authorization and business policy remain in the email domain service; the change stays in GraphQL response/error mapping.

Regression coverage checks the missing-result classification for archive, mark-seen, mark-unread, and label mutations, and exercises a restored archive followed by a notification read with both retryable and terminal responses.

Validation:
- 151 tests passed across the normalized-cache exchange and GraphQL mutation retry suites.
- `just check` passed.
- All 43 `graphql_email` tests passed with `SQLX_OFFLINE` unset, using an isolated local Postgres database initialized from this checkout's migrations: `nix develop --command env -u SQLX_OFFLINE DATABASE_URL=<isolated-local-database> cargo test -p graphql_email`.
- Production investigation confirmed the affected browser's persisted queue and the trashed-thread lookup discrepancy; the separate signed-in browser persisted channel/thread reads across refresh. The backend patch has not been deployed or exercised end-to-end.

This is a focused incident fix. It does not change global queue ordering or bound/isolate retries. A separate design is needed to prevent other persistently retryable operations from blocking unrelated writes while preserving pending data and dependent-operation ordering.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`

## Prior art

_not recorded_
