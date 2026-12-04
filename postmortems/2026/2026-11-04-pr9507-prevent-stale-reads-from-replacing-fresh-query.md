---
pr: 9507
title: "fix(cache): prevent stale reads from replacing fresh query results"
date: 2026-11-04
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
severity: user-facing
source: enriched
---

# fix(cache): prevent stale reads from replacing fresh query results

[#9507](https://github.com/macro-inc/macro/pull/9507), merged 2026-11-04.

## Symptom

Opening an unread email could briefly replace a fresh message list with an older one, causing the expanded card to jump.

## Root cause

An affected cache reread could start during a network request and publish its older result after the fresh result.

## Fix

Use the cache-read version guard for affected rereads in `normalized-cache-exchange.ts`. Reconcile pending optimistic edits against the newly persisted server snapshot.

## How it was found

_not recorded_

## Prevention

`normalized-cache-exchange.test.ts` covers the read and persistence races and optimistic reconciliation.

## Prior art

None found.
