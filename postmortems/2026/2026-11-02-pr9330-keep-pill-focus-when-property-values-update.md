---
pr: 9330
title: "fix(properties): keep pill focus when property values update"
date: 2026-11-02
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors-property/entity-key-properties.test.tsx"
  - "apps/web/src/features/entity/extractors-property/entity-key-properties.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/features/projects/views/project-workspace.test.tsx"
  - "apps/web/src/features/projects/views/project-workspace.tsx"
  - "apps/web/src/lib/core/component/TaskPreviewProperties.test.tsx"
  - "apps/web/src/lib/core/component/TaskPropertiesPreview.tsx"
severity: user-facing
source: enriched
---

# fix(properties): keep pill focus when property values update

[#9330](https://github.com/macro-inc/macro/pull/9330), merged 2026-11-02.

## Symptom

Picking a property on Project Overview could drop keyboard focus to the page body after saving.

## Root cause

The pills rendered through `For` using object identity. Source emissions recreated those objects and remounted the control just after it regained focus.

## Fix

`project-workspace.tsx` keys pills by `propertyDefinitionId`. The same stable key is used in task row, preview, and inbox card controls.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/projects/views/project-workspace.test.tsx` and the task preview, inbox card, and entity property tests cover preservation across property updates.

## Prior art

None found.
