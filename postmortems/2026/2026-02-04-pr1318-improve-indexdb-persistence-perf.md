---
pr: 1318
title: "fix(persistence): improve indexdb persistence perf"
date: 2026-02-04
area: "persistence"
crates: []
paths:
  - "js/app/packages/queries/storage/idb.ts"
severity: user-facing
source: enriched
---

# fix(persistence): improve indexdb persistence perf

[#1318](https://github.com/macro-inc/macro/pull/1318), merged 2026-02-04.

## Symptom

Persisting the query cache in IndexedDB incurred unnecessary work.

## Root cause

In `queries/storage/idb.ts`, persistence opened database connections repeatedly, flushed each update, and serialized the client to a string.

## Fix

The persister caches IndexedDB connections by database name and debounces flushes, with a one-second default. It stores and reads `PersistedClient` values directly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
