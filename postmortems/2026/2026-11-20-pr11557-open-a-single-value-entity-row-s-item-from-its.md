---
pr: 11557
title: "fix(property): open a single-value entity row's item from its name"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/component/EntityLinkPill.test.tsx"
  - "apps/web/src/features/property/component/EntityLinkPill.tsx"
  - "apps/web/src/features/property/component/ProjectLinkPill.test.tsx"
  - "apps/web/src/features/property/component/ProjectLinkPill.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.single-entity.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(property): open a single-value entity row's item from its name

[#11557](https://github.com/macro-inc/macro/pull/11557), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

In an item's side panel, a single-value entity property (Parent Task, or a custom property holding one contact, company, document or project) was one pill whose whole surface opened the picker. The value could not be opened from there, and someone who could not edit the item got a pill that did nothing.

The same value pinned under the title already opens its item, multi-value chips open theirs, and the Source and Project rows in the same panel already split into a name and a caret.

## Fix

```
 single-value row in the side panel

 Parent Task   ┌────────────────────┬───┐
               │ [icon] Fix login   │ v │   name  -> opens the item (shift: new split)
               └────────────────────┴───┘   caret -> opens the picker (editors only)

 an empty value, a person, a value with nothing to open: one pill that opens the picker
```

The row reuses the pills the title row and the Source and Project rows already use: `EntityLinkPill`, and `ProjectLinkPill` for a project. Both open through the app's link navigation, which brings forward a split that already shows the item instead of opening it twice.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/component/EntityLinkPill.test.tsx`
- `apps/web/src/features/property/component/ProjectLinkPill.test.tsx`
- `apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.single-entity.test.tsx`

## Prior art

_not recorded_
