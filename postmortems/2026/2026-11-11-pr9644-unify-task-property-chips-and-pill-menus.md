---
pr: 9644
title: "fix(property): unify task property chips and pill menus"
date: 2026-11-11
area: "property"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/src/features/block-md/component/InlinePropertyValue.project.test.tsx"
  - "apps/web/src/features/block-md/component/InlinePropertyValue.test.tsx"
  - "apps/web/src/features/block-md/component/InlinePropertyValue.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/component/EntityLinkPill.test.tsx"
  - "apps/web/src/features/property/component/EntityLinkPill.tsx"
  - "apps/web/src/features/property/component/PropertyValuePill.tsx"
  - "apps/web/src/features/property/component/SourceLinkPill.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/features/property/side-panel/properties/PropertyRowActions.tsx"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
severity: user-facing
source: backfilled
---

# fix(property): unify task property chips and pill menus

[#9644](https://github.com/macro-inc/macro/pull/9644), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

Task property pills behaved inconsistently:

- The hover menu on a task's Project pill had no way to unlink the value. Its "Delete from item" did nearly the same thing as Unpin.
- Single-entity chips such as Company could not be opened. Clicking one opened the search dropdown instead.
- In the side panel, rows without a remove button collapsed their action slot. That pushed their pin out of line with the other rows.

## Fix

Every chip now follows the same layout and the same CRUD model:

```
 single-entity chip (Company, Project, Source, ...)
 ┌────────────────────────┬───┐
 │ [icon] Acme Inc        │ ▾ │   name  -> opens the item (shift: new split)
 └────────────────────────┴───┘   caret -> opens the editor (only when editable)

 read-only:  [icon] Acme Inc           (name still opens, no caret)
 empty:      [+ Company]               (opens the editor to pick a value)

 hover menu (inline task pills)
 ┌──────────────────────┐
 │ Open / edit          │
 │ ⛓ Unlink             │  clear the value, keep the property
 │ 📌 Unpin property    │  hide the property from this item
 └──────────────────────┘

 side panel row (fixed columns)
 [🗑][📌] Label ........ value      trash first, pin always in the same column
 [  ][📌] Label ........ value      a reserved slot keeps rows aligned
 [🗑][+][📌] Label ..... value      rows with Add: + beside the pin, trash shows left of it
```

| Action | How |
| --- | --- |
| Create | Add the property, or click an empty chip and pick a value |
| Read | Click the chip's name to open the linked item |
| Update | Click the caret, or the pill, to open the editor |
| Unlink | Hover menu → Unlink, which saves an empty value; required properties such as Status don't offer it |
| Unpin | Hover menu → Unpin property, or the side-panel pin |
| Remove | Side-panel trash, on the left of the row |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/InlinePropertyValue.project.test.tsx`
- `apps/web/src/features/block-md/component/InlinePropertyValue.test.tsx`
- `apps/web/src/features/property/component/EntityLinkPill.test.tsx`

## Prior art

_not recorded_
