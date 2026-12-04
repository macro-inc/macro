---
pr: 2536
title: "fix(tasks): improve assignee property editing UX"
date: 2026-04-13
area: "tasks"
crates: []
paths:
  - "js/app/packages/core/component/Properties/component/modal/EditPropertyValueModal.tsx"
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
  - "js/app/packages/core/component/Properties/component/propertyValue/EntityIcon.tsx"
  - "js/app/packages/core/component/Properties/component/propertyValue/EntityValue.tsx"
severity: user-facing
source: backfilled
---

# fix(tasks): improve assignee property editing UX

[#2536](https://github.com/macro-inc/macro/pull/2536), merged 2026-04-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Made the entire entity badge clickable to open the assignee edit modal, instead of only the small hover edit button
- Always pass `onEdit` to `EntityIcon` for all entity properties (not just single-select), fixing multi-select assignee editing
- Added `stopPropagation` on the delete button container to prevent edit modal from opening when removing an assignee

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
