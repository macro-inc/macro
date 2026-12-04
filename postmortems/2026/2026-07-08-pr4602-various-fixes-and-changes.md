---
pr: 4602
title: "fix(inbox): various fixes and changes"
date: 2026-07-08
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
  - "js/app/packages/app/component/next-soup/filters/predicates.ts"
  - "js/app/packages/app/component/next-soup/soup-view/date-group-header.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/section-header.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/date-group-header.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/task-group-header.tsx"
  - "js/app/packages/app/component/next-soup/utils.ts"
  - "js/app/packages/core/constant/featureFlags.ts"
severity: user-facing
source: backfilled
---

# fix(inbox): various fixes and changes

[#4602](https://github.com/macro-inc/macro/pull/4602), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fixes DM name, avatar, and content displays showing wrong content
- Refactors group headers. Changes inbox group header to be the same as the task group header
- Fixes group by active for old inbox, uses feature flag to make change
- Fixes channel threads showing for old inbox
- Fixes wide split breakpoint width causing panel to show on mobile
- Updates mark done handling to not clear channel thread notifications when marking channel as done and vice versa. Enabled only for new inbox cases

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
