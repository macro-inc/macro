---
pr: 6028
title: "fix(web): clear channel soup notifications on open"
date: 2026-08-31
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/actions/use-block-entity-commands.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/create-soup-entity-actions.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/notification/entity-mutations.ts"
  - "apps/web/src/lib/queries/notification/tests/entity-mutations.test.ts"
  - "apps/web/src/lib/queries/notification/tests/user-notifications.test.tsx"
  - "apps/web/src/lib/queries/notification/user-notifications.ts"
severity: user-facing
source: backfilled
---

# fix(web): clear channel soup notifications on open

[#6028](https://github.com/macro-inc/macro/pull/6028), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

fixes an issue on gql where channel notifications were not being marked as read

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts`
- `apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts`
- `apps/web/src/features/next-soup/utils.test.ts`
- `apps/web/src/lib/queries/notification/tests/entity-mutations.test.ts`
- `apps/web/src/lib/queries/notification/tests/user-notifications.test.tsx`

## Prior art

_not recorded_
