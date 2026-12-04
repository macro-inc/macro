---
pr: 11542
title: "fix(property): open a collection chip's item instead of its picker"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/component/EntityLinkPill.test.tsx"
  - "apps/web/src/features/property/component/EntityLinkPill.tsx"
  - "apps/web/src/features/property/component/propertyValue/EntityIcon.tsx"
  - "apps/web/src/features/property/composed/PropertyDisplay.tsx"
  - "apps/web/src/features/property/extractors/PropertyAddButton.tsx"
  - "apps/web/src/features/property/extractors/PropertyRemoveButton.tsx"
  - "apps/web/src/features/property/extractors/index.ts"
  - "apps/web/src/features/property/hooks/usePropertyEntityLink.ts"
  - "apps/web/src/features/property/property.ts"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.chips.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(property): open a collection chip's item instead of its picker

[#11542](https://github.com/macro-inc/macro/pull/11542), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

In an item's side panel, a multi-value entity property (Contacts, Companies, Depends On, Relevant Docs, or a custom one) shows each value as a chip. Only document and task chips opened their item. Every other value (a contact, company, channel, chat, email, folder or project) was a button that opened the property's picker, so clicking a contact changed the list instead of opening the contact. Someone who could not edit the item got a chip that did nothing.

Single-value pills already work the other way round: the name opens the item and a separate control edits it.

## Fix

```
 collection row in the side panel
 Contacts ................................ [+] [pin]   + opens the picker

 ┌─────────────────────┬───┐
 │ [icon] Ada Lovelace │ × │   name -> opens the item (shift: new split)
 └─────────────────────┴───┘   ×    -> removes this value (editors only)

 a value with nothing to open (a person, a call record): plain text
```

`usePropertyEntityLink` holds the one way to open a referenced item: the mention-link navigation (which brings forward a split that already shows the item instead of opening it twice), a new split on Shift, and `openProject` for a project. `EntityLinkPill` did this inline for single values. It now takes it from the hook, and the collection chip uses the same hook for every value that is not a document or task.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/component/EntityLinkPill.test.tsx`
- `apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.chips.test.tsx`
- `apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.test.tsx`
- `apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.test.tsx`

## Prior art

_not recorded_
