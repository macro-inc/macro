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
source: backfilled
---

# fix(list): step past an item another split shows on the next j or k

[#13080](https://github.com/macro-inc/macro/pull/13080), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

With a thread or task open, `j`/`k` (or the header's arrows) step to the next or previous item in its list. When that item is open in another split, the open is refused with "Content already open" and the open item stays the same. Stepping always starts from the open item, so every further press reached the same item again and repeated the toast: the person couldn't step past it.

## Fix

The shared stepping hook (`useListDetailNavigation`) remembers the last step that opened something. While the open item is still the one that step started from, meaning the open was refused, the next step in the same direction passes over that item, wherever it now sits, and goes on to the one after it. It passes over the item only while another split still shows it: Mail and Tasks answer through the preview guard's new `shownElsewhere`, which asks the layout without a toast or an activation, so an item whose split has closed can be reached again. The Notifications and Home lists behave the same way: the first press moves the cursor onto the held item, and the next press moves past it. A step the other way still starts from the open item, and any change of the open item forgets the step.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/list/use-list-detail-navigation.test.ts`
- `apps/web/src/features/email-view/queries/use-reminder-email-source.test.ts`
- `apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts`
- `apps/web/src/features/tasks-view/components/TasksDetailView.test.tsx`

## Prior art

_not recorded_
