---
pr: 13080
title: "fix(list): step past an item another split shows on the next j or k"
date: 2026-12-02
area: "list"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/components/list/use-list-detail-navigation.test.ts"
  - "apps/web/src/components/list/use-list-detail-navigation.ts"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/queries/use-reminder-email-source.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.test.tsx"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(list): step past an item another split shows on the next j or k

[#13080](https://github.com/macro-inc/macro/pull/13080), merged 2026-12-02.

## Symptom

Stepping through open Mail threads or tasks could repeatedly hit “Content already open” and never advance past the blocked item.

## Root cause

`useListDetailNavigation` started each step from the currently open item even after another split prevented the previous step.

## Fix

The hook remembers the refused target and skips it on the next step in the same direction while it remains open elsewhere. `createPreviewSelectionGuard` exposes a read-only check for that state.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/list/use-list-detail-navigation.test.ts` covers stepping past a blocked target.

## Prior art

- [#13052](https://github.com/macro-inc/macro/pull/13052): addressed list keys for items already open in another split.
