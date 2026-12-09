---
pr: 6891
title: "fix(soup): stop soup list refresh storms from notifications, agent sessions, and PR updates"
date: 2026-09-23
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/next-soup/filters/query-filters.test.ts"
  - "apps/web/src/features/next-soup/filters/query-filters.ts"
  - "apps/web/src/lib/queries/agent-session/list-sync.test.ts"
  - "apps/web/src/lib/queries/agent-session/list-sync.ts"
  - "apps/web/src/lib/queries/agent-session/session-metadata-sync.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "apps/web/src/lib/queries/soup/refresh.test.ts"
  - "apps/web/src/lib/queries/soup/refresh.ts"
  - "apps/web/src/lib/queries/storage/pr-mention-sync.test.ts"
  - "apps/web/src/lib/queries/storage/pr-mention-sync.ts"
severity: user-facing
source: enriched
---

# fix(soup): stop soup list refresh storms from notifications, agent sessions, and PR updates

[#6891](https://github.com/macro-inc/macro/pull/6891), merged 2026-09-23.

## Symptom

Notification and session events triggered repeated Soup queries that saturated the read replica.

## Root cause

`refetchSoupEntity` treated GraphQL-mode misses in the REST normalizer as a reason to invalidate all REST feeds. Session and PR events also triggered broad refreshes.

## Fix

`normalized-cache/operations.ts` avoids fetching those misses and preserves local creation inserts. `list-sync.ts` and `refresh.ts` scope existing-session refreshes to dependents, and startup and PR updates stop refreshing lists globally.

## How it was found

Replica telemetry attributed the load to recently viewed and unread inbox queries after the GraphQL rollout.

## Prevention

`apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts`, `apps/web/src/lib/queries/soup/refresh.test.ts`, and `apps/web/src/lib/queries/agent-session/list-sync.test.ts` cover misses, creation, and dependent refresh.

## Prior art

- [#6749](https://github.com/macro-inc/macro/pull/6749): introduced the agent-session list refresh narrowed here.
