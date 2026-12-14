---
pr: 1496
title: "fix(soup): stop the PR record read waiting out the cache-read deadline"
date: 2026-12-14
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/entity-input.ts"
  - "apps/web/src/features/block-pr/data/queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/by-id-direct-read.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/entity-input.test.ts"
  - "postmortems/2026/2026-12-14-pr1496-stop-the-pr-record-read-waiting-out-the-cache-read-deadline.md"
severity: user-facing
source: written
---

# fix(soup): stop the PR record read waiting out the cache-read deadline

[#1496](https://github.com/macro-inc/macro-internal/pull/1496).

## Symptom

Every sampled PR page load waited about 1.1 s for the PR record (`cache_read.waited_ms` p50 1,108 ms), then read it from the server directly.

## Root cause

The PR record's exact lookup carried the `ALL` mail view that every exact entity input sets. A cached mail view routes a Soup read down the Mail path, which never starts the maintained predicate query. `followCache` still counted the read as readable, so it waited for that query's status to leave `idle` until the 1 s cache-read deadline started a direct read.

## Fix

`readable` now uses the same request the maintained query is built from, so a by-ID read whose maintained query never runs settles at once as `no-cache` and reads through the cache client. The PR record lookup also drops the mail view (`buildGraphqlNonEmailEntitySoupInput`), which avoids the Mail path's local evaluation on every cache change. In a real-engine browser harness the record went from about 1,140 ms to 155 ms cold.

## How it was found

Production perf traces of the PR page: a 6 ms local evaluation, a gap of about a second with no cache work, then the direct read.

## Prevention

`by-id-direct-read.test.ts` mounts a by-ID read with `emailView: 'ALL'` and fails if it waits for the deadline or reads the server directly. A call-site test bounds the PR record read's engine calls at 5 and 10 mounted reads.

## Prior art

- [#12523](https://github.com/macro-inc/macro/pull/12523) postmortems/2026/2026-12-01-pr12523-one-not-ready-policy-for-soup-and-calendar-reads.md: introduced the one-second cache-read deadline; this fix stops reads waiting on a cache query that never runs.
