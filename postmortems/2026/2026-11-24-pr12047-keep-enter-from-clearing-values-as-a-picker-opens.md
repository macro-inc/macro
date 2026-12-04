---
pr: 12047
title: "fix(properties): keep Enter from clearing values as a picker opens"
date: 2026-11-24
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/property/editor/entity-property-editor.tsx"
  - "apps/web/src/features/property/editor/guarded-highlight.ts"
  - "apps/web/src/features/property/editor/link-property-editor.tsx"
  - "apps/web/src/features/property/editor/saved-value-guard.test.tsx"
  - "apps/web/src/features/property/editor/saved-value-status.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(properties): keep Enter from clearing values as a picker opens

[#12047](https://github.com/macro-inc/macro/pull/12047), merged 2026-11-24.

## Symptom

Pressing Enter immediately after opening a populated property picker could clear every value.

## Root cause

The select, entity, and tag pickers highlighted the first row by default, and that row was Clear all when the search was empty.

## Fix

The property editors use `guarded-highlight.ts` to start without a highlighted option on an empty query. Arrow or pointer navigation can select Clear all, and typing still selects a match.

## How it was found

_not recorded_

## Prevention

`property/editor/saved-value-guard.test.tsx` adds coverage for picker value protection.

## Prior art

None found.
