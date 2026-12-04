---
pr: 10538
title: "fix(graphql-cache): keep live views for every open reader"
date: 2026-11-12
area: "graphql-cache"
crates:
  - "cache-core"
  - "client"
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-live-query.test.ts"
  - "crates/client/cache-core/AGENTS.md"
  - "crates/client/cache-core/src/engine/live_query.rs"
  - "crates/client/cache-core/src/engine/live_query/test.rs"
severity: user-facing
source: backfilled
---

# fix(graphql-cache): keep live views for every open reader

[#10538](https://github.com/macro-inc/macro/pull/10538), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The cache engine retained at most 32 live views in an LRU. Every visible reader reads its view after each cache write, in rotation. Once more readers exist than slots, each read evicts the view the next reader needs, so every read misses, rebuilds the whole view and returns every row flagged as a reset. The page then discards and rebuilds its rows.

A channel pane now registers more views than the old bound, because the chat sidebar sections resolve their channels through per-section queries, and every tab of a browser profile shares one engine. The result was multi-megabyte results per write on an otherwise idle page, fast heap growth, and renderer out-of-memory crashes with several panes or tabs open.

## Fix

- Raise the engine's live view bound from 32 to 256, and the native host's descriptor cache to match (now exported so its test follows the constant).
- Add an engine test with more rotating readers than the old bound; it fails before the change with a rebuild on the first read.
- Update the cache-core guide and the cache design doc.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/host/tauri-live-query.test.ts`

## Prior art

_not recorded_
