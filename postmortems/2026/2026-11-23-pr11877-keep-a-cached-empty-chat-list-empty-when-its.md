---
pr: 11877
title: "fix(desktop): keep a cached empty Chat list empty when its refresh fails offline"
date: 2026-11-23
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/queries.test.ts"
  - "apps/web/src/features/channels-view/queries.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): keep a cached empty Chat list empty when its refresh fails offline

[#11877](https://github.com/macro-inc/macro/pull/11877), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-28: Offline Chat shows 'Couldn't load conversations' instead of 'No conversations yet' after the empty conversation list loaded online

## Fix

An empty channel list reported its network error whenever it had no rows, even when a cached page had answered empty, so offline Chat replaced the empty state with a load error. The list now reports that error only while no cached or fetched page has answered, which keeps the never-loaded case (df-19) as an error.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/offline-chat-empty-err/evidence/after/`: same native run, offline Chat shows "No conversations yet" under both sections.
- **Checks:** `just check`, `bun run check` (apps/web), `bun run test src/features/channels-view src/lib/queries/channel src/lib/queries/soup/graphql/items.test.ts` (925 tests pass). A new unit test covers the cached empty page, and the existing test for the never-loaded list still expects the error.

## Prior art

_not recorded_
