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
source: enriched
---

# fix(inbox): various fixes and changes

[#4602](https://github.com/macro-inc/macro/pull/4602), merged 2026-07-08.

## Symptom

Inbox direct messages could show the wrong name, avatar, or content. The old inbox also showed date groups and channel threads intended for the new inbox.

## Root cause

The inbox applied new view presets to both modes, and Mark Done did not distinguish the new inbox's separate channel and thread targets.

## Fix

Gate date grouping in `soup-filter-presets.ts` and update the inbox predicates and mark-done action for the new mode. Share the group header presentation and adjust the split breakpoint and direct-message displays.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
