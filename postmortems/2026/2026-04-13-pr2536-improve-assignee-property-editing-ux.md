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
source: enriched
---

# fix(tasks): improve assignee property editing UX

[#2536](https://github.com/macro-inc/macro/pull/2536), merged 2026-04-13.

## Symptom

The assignee badge could only be edited through a small hover action, multi-select assignees lacked that edit action, and removing an assignee could open the edit modal.

## Root cause

`EntityValue.tsx` restricted `onEdit` to single-select properties, and badge actions in `EntityIcon.tsx` did not isolate removal clicks.

## Fix

Make the badge open the editor and provide `onEdit` for all entity properties. Stop propagation from the remove control. In `EditPropertyValueModal.tsx`, capture the original selections and add Cancel and Done controls for multi-select editing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
