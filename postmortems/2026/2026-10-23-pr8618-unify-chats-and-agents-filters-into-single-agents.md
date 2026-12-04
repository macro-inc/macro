---
pr: 8618
title: "fix(home): unify chats and agents filters into single agents filter"
date: 2026-10-23
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeFilters.tsx"
  - "apps/web/src/features/home/home-facets.ts"
  - "apps/web/src/features/home/persistence.ts"
  - "apps/web/src/features/home/queries/home-search.ts"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/features/home/types.ts"
  - "apps/web/src/features/home/work-feed/home-scope.ts"
severity: user-facing
source: backfilled
---

# fix(home): unify chats and agents filters into single agents filter

[#8618](https://github.com/macro-inc/macro/pull/8618), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

The home filter menu was showing both "Chats" and "Agents" as separate filter options, which was confusing to users. With agent sessions being the primary entity type now, having a separate "Chats" filter for the legacy chat entity type created unnecessary complexity in the UI.

## Fix

- Remove `'chats'` from `HomeTypeFilter` type definition
- Update `'agents'` filter facet to match both `'agent_session'` and legacy `'chat'` entity types (clause includes both `chatId` and `agentSessionId`, predicate checks both entity types)
- Remove chats icon from filter menu `FILTER_ICONS` map
- Update `home-search.ts` to include both agent sessions and chats when agents filter is selected
- Update work feed scope mapping to include both `'agent_session'` and `'chat'` types for agents filter
- Update test to expect both entity types when filtering by agents


<div><a href="https://cursor.com/agents/bc-a6000560-6909-4a52-beed-b20b768805ba?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-a6000560-6909-4a52-beed-b20b768805ba&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/queries/use-home-query.test.ts`

## Prior art

_not recorded_
