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
source: enriched
---

# fix(email): unblock notification reads after unavailable archive replies

[#7355](https://github.com/macro-inc/macro/pull/7355), merged 2026-10-02.

## Symptom

Unread indicators cleared optimistically but came back after refresh while an archived email operation retried in the shared queue.

## Root cause

An archive could commit for a thread in Trash and then find no thread in the All Mail projection. `graphql_email` classified the missing post-write result as retryable.

## Fix

`graphql_email/src/mutation.rs` returns terminal `NOT_FOUND` for a missing thread after a successful write. The durable queue can settle the operation and process later notification reads.

## How it was found

The affected browser showed hundreds of archive retries and queued writes.

## Prevention

`mutation/test/archive.rs` covers the terminal missing result, and `normalized-cache-exchange.test.ts` adds durable queue regression coverage.

## Prior art

None found.
