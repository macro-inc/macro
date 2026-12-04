---
pr: 10254
title: "fix(cache): prevent tab freezes when resuming the cache"
date: 2026-11-10
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
severity: user-facing
source: enriched
---

# fix(cache): prevent tab freezes when resuming the cache

[#10254](https://github.com/macro-inc/macro/pull/10254), merged 2026-11-10.

## Symptom

Returning to a backgrounded tab could freeze it when the cache worker notified contact observers.

## Root cause

Observers could resubscribe during direct iteration over the live subscriber set, extending dispatch indefinitely.

## Fix

Snapshot generation listeners in `worker-host.ts` and skip those removed before their turn. Use the same dispatch for replacement, reset, and resume.

## How it was found

_not recorded_

## Prevention

Add the resubscription regression in `apps/web/src/lib/graphql-cache/host/worker-host.test.ts`.

## Prior art

None found.
