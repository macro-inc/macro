---
pr: 11926
title: "fix(properties): set Link values in the property editor"
date: 2026-11-24
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/property/editor/link-property-editor.test.tsx"
  - "apps/web/src/features/property/editor/link-property-editor.tsx"
  - "apps/web/src/features/property/editors/inline/InlineLinkEditor.tsx"
  - "apps/web/src/features/property/utils/index.ts"
  - "apps/web/src/features/property/utils/linkValues.ts"
  - "apps/web/src/features/property/utils/validation.ts"
severity: user-facing
source: backfilled
---

# fix(properties): set Link values in the property editor

[#11926](https://github.com/macro-inc/macro/pull/11926), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

The property editor showed "Link editing not yet implemented" for every Link property. That editor opens right after you create a property from **Add property** to set its first value, from the command menu's property commands, for a multi-item selection, from a Link pill under a task title, and from the task composer's **Add property**. In all of those a Link property could not be given a value; it had to be set afterwards from the property row.

## Fix

The editor's search field takes the URL, the same way it takes a text or number value:

```
typed "linkedin.com/in/x"   →  Set LinkedIn to https://linkedin.com/in/x   (Enter)
                               https://linkedin.com/in/old        Remove
nothing typed, no links     →  Type or paste a URL
```

- Enter (or a click) on the first row sets the link. A property that holds several links adds it instead (`Add https://…`).
- The item's current links are listed below; picking one removes it, and removing the last clears the value. With two or more links a **Clear all** row follows, as in the select and entity editors.
- With nothing typed, no row is highlighted, so Enter right after opening removes nothing; the arrow keys or the pointer pick a link to remove.
- Every link save closes the editor, as the text editor does. Shift does not keep it open: the listed links come from the property, which is stale until the save lands, so a second edit could undo the first.
- Input that is not a URL or is already linked shows the row's error message on a disabled row, so Enter saves nothing.
- With several items selected, no links are listed and the URL replaces each item's value, the way the select and entity editors set one value on every selected item.
- Opened on a property definition for one saved item (a command-menu edit on a row whose properties aren't cached yet), a multi-link property shows "Loading links…" and adds nothing until the item's properties are read, so an add can't drop links it hasn't seen. A single link is replaced either way, so it stays editable.

Validation and the saved value are the property row's own: `addLinkValue` / `removeLinkValue` in `utils/linkValues.ts` (adds `https://` to a scheme-less URL, rejects what `new URL` rejects and duplicates, saves `{ valueType: 'LINK', values: string[] | null }`). The row's inline editor now calls the same functions, so the two cannot drift.

Desktop (a single-link property with a link, typing a new one) and phone (the same editor as a sheet):

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editor/link-property-editor.test.tsx`

## Prior art

_not recorded_
