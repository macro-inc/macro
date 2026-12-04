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
source: backfilled
---

# fix(ios): keep navigation visible while offline queries are pending

[#8497](https://github.com/macro-inc/macro/pull/8497), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Cold iOS launch with unreachable services can leave the entire app blank
although its GraphQL cache is populated. Navigation eagerly reads pending
notification preferences, allowing a badge query to suspend the app shell.

Tracks [Macro task](https://macro.com/app/tasks/01a1605f-dd9a-7721-bc16-54aff2021921).

## Fix

- Guard preferences and navigation badge queries with `queryReadyGate`,
  including paused requests that are pending without being loading.
- Keep cached preferences and unread state usable after refetch failures.
- Cover pending and paused preferences through real Solid Query/Suspense
  resources, and document cold-start navigation behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/use-navigation-unread.test.tsx`
- `apps/web/src/features/home/queries/use-home-unread-query.test.ts`

## Prior art

_not recorded_
