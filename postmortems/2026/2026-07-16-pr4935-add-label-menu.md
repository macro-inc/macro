---
pr: 4935
title: "fix(tags): add label menu"
date: 2026-07-16
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/tags/TagPicker.tsx"
  - "apps/web/src/features/property/tags/useDocTags.ts"
  - "apps/web/src/lib/queries/properties/entity.ts"
severity: user-facing
source: enriched
---

# fix(tags): add label menu

[#4935](https://github.com/macro-inc/macro/pull/4935), merged 2026-07-16.

## Symptom

Choosing Add label from a row context menu did not reliably open the picker.

## Root cause

The context-menu handoff could trigger the popover's initial outside events and dismiss
it.

## Fix

`apps/web/src/features/property/tags/TagPicker.tsx` suppresses initial outside events
for the popover handoff. `useDocTags.ts` and
`apps/web/src/lib/queries/properties/entity.ts` save the staged selection through one
optimistic update with parallel option deltas and rollback for failed deltas.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4415](https://github.com/macro-inc/macro/pull/4415): Introduces the atomic option deltas used when saving tags.
