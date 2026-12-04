---
pr: 9029
title: "fix(command): keep matching channels visible and prioritized"
date: 2026-10-28
area: "command"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(command): keep matching channels visible and prioritized

[#9029](https://github.com/macro-inc/macro/pull/9029), merged 2026-10-28.

## Symptom

Matching channels could disappear from Command-K while its cache was incomplete, or rank below less relevant contacts and sessions.

## Root cause

With caching enabled, Quick Access treated the cached channel subset as authoritative, and the shared ranker lacked a general channel boost.

## Fix

Merge complete channel data with cached channels in `QuickAccessSource.tsx`, preserving cached metadata and newer timestamps. Boost matching channels and DMs in the shared desktop and mobile ranker.

## How it was found

_not recorded_

## Prevention

Add merge, ranking and rename coverage in `QuickAccessSource.test.ts` and `rank-command-search-items.test.ts`.

## Prior art

None found.
