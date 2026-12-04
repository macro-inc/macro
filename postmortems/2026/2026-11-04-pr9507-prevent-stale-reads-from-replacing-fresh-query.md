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
source: backfilled
---

# fix(cache): prevent stale reads from replacing fresh query results

[#9507](https://github.com/macro-inc/macro/pull/9507), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Opening an unread email thread could replace a fresh message list with an older cached list, then restore it again. The last-message expansion rule followed each replacement, making message cards jump during loading.

## Fix

- Apply the shared cache-read version guard to affected rereads that start during a network request, so a newer published result supersedes them.
- Reconcile pending optimistic edits against the persisted fresh snapshot through the existing watched-read and fallback paths.
- Cover both sides of the persistence race and optimistic reconciliation, and update the cache ordering guide.

[Cropped browser recording](https://gab-dev.tail90e751.ts.net/email-cache-race-pr9507/)

[Agent session](https://macro.com/app/agent/d85644cf-e88c-534b-a05f-54225f35211a)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`

## Prior art

_not recorded_
