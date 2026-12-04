---
pr: 9771
title: "fix(graphql-cache): stop a dropped link repair stalling the mutation queue"
date: 2026-11-05
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
severity: user-facing
source: enriched
---

# fix(graphql-cache): stop a dropped link repair stalling the mutation queue

[#9771](https://github.com/macro-inc/macro/pull/9771), merged 2026-11-05.

## Symptom

After an optimistic edit had saved, later GraphQL mutations could wait for a 60-second timeout.

## Root cause

The cached relation repair shared a key with an outstanding reread, so urql dropped the repair query while the strict mutation queue waited for its result.

## Fix

Give link repair queries distinct operation keys in `normalized-cache-exchange.ts`. The awaited repair can dispatch even while a reread is outstanding.

## How it was found

_not recorded_

## Prevention

Added overlapping-reread coverage in `normalized-cache-exchange.test.ts`.

## Prior art

None found.
