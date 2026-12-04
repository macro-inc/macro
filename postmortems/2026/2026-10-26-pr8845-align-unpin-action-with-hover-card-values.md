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
source: enriched
---

# fix(properties): align unpin action with hover-card values

[#8845](https://github.com/macro-inc/macro/pull/8845), merged 2026-10-26.

## Symptom

The Unpin action used a full row below the inline property value.

## Root cause

_not recorded_

## Fix

Render Unpin as a compact icon button beside the value in row layouts and beside the key in column layouts. Keep the edit permission and pending-removal checks in `InlinePropertyValue.tsx`, and retain the delete action in the footer.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/block-md/component/InlinePropertyValue.test.tsx` for the inline action.

## Prior art

None found.
