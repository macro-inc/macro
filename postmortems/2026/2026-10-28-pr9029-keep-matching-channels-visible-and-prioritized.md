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
source: backfilled
---

# fix(command): keep matching channels visible and prioritized

[#9029](https://github.com/macro-inc/macro/pull/9029), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Matching channels could disappear from Cmd-K while the local cache was
incomplete, or rank below recent contacts and agent sessions despite a
closer name match.

## Fix

- Merge the complete loaded channel list into Quick Access while keeping
  cached metadata and the newest view time for duplicate channels.
- Apply the channel and DM ranking boost to desktop Cmd-K and mobile name
  search, preserving multiword matching and internal-people ordering.
- Preserve current cached names for projected results beyond the recent
  channel list, and cover cache hydration, ranking, and rename regressions.
- Refresh all channel metadata during hydration and record source counts
  and the latest channel-index build duration on cache-search traces.
- Update the web and navigation guides to describe the shared behavior.

[Desktop and mobile screenshots](https://gab-dev.tail90e751.ts.net/cmdk-ranking/)
show an older matching channel above a recent agent session with the cache
enabled and the channel absent from it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/rank-command-search-items.test.ts`
- `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts`

## Prior art

_not recorded_
