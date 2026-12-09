---
pr: 3863
title: "fix(md): proper reactivity for task edit, fix(md): proper permissions for task discussion"
date: 2026-06-09
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/TaskDiscussion.tsx"
  - "js/app/packages/property/src/context/PropertiesContext.tsx"
severity: user-facing
source: enriched
---

# fix(md): proper reactivity for task edit, fix(md): proper permissions for task discussion

[#3863](https://github.com/macro-inc/macro/pull/3863), merged 2026-06-09.

## Symptom

Task property editability could go stale. Users with comment permission could also miss Markdown task discussion actions.

## Root cause

`PropertiesProvider` captured its props as static context values, and `TaskDiscussion` gated comment actions on edit permission.

## Fix

`js/app/packages/property/src/context/PropertiesContext.tsx` exposes getters for `entityType`, `canEdit`, and `documentName`. `js/app/packages/block-md/component/TaskDiscussion.tsx` uses `useCanComment` for discussion controls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
