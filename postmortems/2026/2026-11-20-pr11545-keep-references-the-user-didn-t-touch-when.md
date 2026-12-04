---
pr: 11545
title: "fix(property): keep references the user didn't touch when editing a multi-entity value"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/core/Root.test.tsx"
  - "apps/web/src/features/property/core/Root.tsx"
  - "apps/web/src/features/property/editor/entity-property-editor.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.tsx"
  - "apps/web/src/features/property/utils/copy-entity-references.ts"
severity: user-facing
source: backfilled
---

# fix(property): keep references the user didn't touch when editing a multi-entity value

[#11545](https://github.com/macro-inc/macro/pull/11545), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Editing a multi-entity property could remove a reference the user never touched. Remove one chip from a side-panel collection, then add something with the picker: a reference that sat after the removed one was gone from the saved value. Nothing warned about it.

The server and every response were correct after the removal. The loss was in the client. A property read from a query is a store, and an update rewrites the objects of its reference list in place: when the first of three references is removed, the object that held the second now holds the third. Three places kept those store objects after a save and read them again later:

- the collection row's accepted values, shown until the query reflects the save;
- `Property.Root`'s pick, shown until the source catches up;
- the entity pickers' staged selection.

After the update the kept list read "second, third" as "third, third". The row showed one chip twice, its copy never matched the query again so it was never dropped, the picker opened from it with the missing reference unchecked, and the next save wrote that to the server.

It does not depend on how the value was written or on the reference's type. It needs a list with an item after the removed one.

## Fix

References kept past the next update are now plain copies, made by one small helper (`utils/copy-entity-references.ts`) at each place that keeps them. The store is left alone; nothing else about saving changes.

## How it was found

_not recorded_

## Prevention

Two regression tests drive a store-backed property through a removal and an in-place update, one through the collection row and one through `Property.Root`. Both fail on `main` with the loss (`doc,doc` where `task,doc` is expected). The picker and the list editor use the same helper and have no test of their own.

## Prior art

_not recorded_
