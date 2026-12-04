---
pr: 8497
title: "fix(ios): keep navigation visible while offline queries are pending"
date: 2026-10-21
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/use-navigation-unread.test.tsx"
  - "apps/web/src/components/app/use-navigation-unread.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(ios): keep navigation visible while offline queries are pending

[#8497](https://github.com/macro-inc/macro/pull/8497), merged 2026-10-21.

## Symptom

An offline cold launch on iOS could leave the app blank despite a populated GraphQL cache.

## Root cause

Navigation eagerly read pending preferences and unread query data. A paused request could be pending without satisfying the old loading guard and suspend the app shell.

## Fix

`use-navigation-unread.ts` and `use-home-unread-query.ts` use `queryReadyGate` before reading reactive query data. Cached preferences and unread state can still be used after a refetch error.

## How it was found

_not recorded_

## Prevention

`use-navigation-unread.test.tsx` and `use-home-unread-query.test.ts` cover pending and paused requests. `docs/agent-guide/navigation.md` records the offline behavior.

## Prior art

None found.
