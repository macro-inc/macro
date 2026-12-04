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
source: enriched
---

# fix(graphql-cache): keep live views for every open reader

[#10538](https://github.com/macro-inc/macro/pull/10538), merged 2026-11-12.

## Symptom

With several panes or tabs open, cache writes could return multi-megabyte resets and eventually exhaust renderer memory.

## Root cause

The live view LRU held 32 entries. With more rotating readers than slots, each read evicted another reader's view and forced a full rebuild on its next turn.

## Fix

The cache engine raises the live view limit to 256, and `tauri-host.ts` matches it for native descriptors. More visible readers retain their incremental views.

## How it was found

The PR measured rotating readers with two channel panes and Tasks, reproducing the overflow condition.

## Prevention

`crates/client/cache-core/src/engine/live_query/test.rs` rotates more readers than the old limit. `apps/web/src/lib/graphql-cache/host/tauri-live-query.test.ts` uses the exported capacity.

## Prior art

None found.
