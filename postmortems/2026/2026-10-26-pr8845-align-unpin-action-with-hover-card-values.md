---
pr: 8845
title: "fix(properties): align unpin action with hover-card values"
date: 2026-10-26
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/InlinePropertyValue.test.tsx"
  - "apps/web/src/features/block-md/component/InlinePropertyValue.tsx"
  - "apps/web/src/features/property/component/PropertyValuePill.tsx"
  - "apps/web/src/features/property/component/propertyValue/PropertyTooltip.tsx"
  - "apps/web/src/features/property/extractors/PropertyTooltip.tsx"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(properties): align unpin action with hover-card values

[#8845](https://github.com/macro-inc/macro/pull/8845), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Unpin takes a full menu row below the property value. Keep the action compact without squeezing column-layout keys, values, or dividers.

## Fix

- Move Unpin to a filled icon-only button, with a 16px gap beside the value in single-row cards.
- Align Unpin with the key in column cards, keeping the divider and value area full-width.
- Retain the Unpin tooltip and accessible name, edit permissions, and pending-delete lock.
- Keep Delete from item in the footer and preserve protected task properties.
- Update the document and task agent guides.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/InlinePropertyValue.test.tsx`

## Prior art

_not recorded_
