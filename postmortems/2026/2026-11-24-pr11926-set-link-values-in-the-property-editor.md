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
source: enriched
---

# fix(properties): set Link values in the property editor

[#11926](https://github.com/macro-inc/macro/pull/11926), merged 2026-11-24.

## Symptom

The property editor displayed Link editing not yet implemented instead of allowing a Link property value to be saved.

## Root cause

`PropertyEditorModal` lacked an editor for the Link value type, although the inline row already handled validation and saving.

## Fix

Add `link-property-editor.tsx` and connect it to the modal. Share URL normalization and validation through `linkValues.ts` and allow existing values to be removed or cleared.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
