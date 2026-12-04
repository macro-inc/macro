---
pr: 5094
title: "fix(task): fix dropdown going up on ct"
date: 2026-07-22
area: "task"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/core/Root.tsx"
  - "apps/web/src/features/property/core/context.ts"
  - "apps/web/src/features/property/editors/popover/EditorPopover.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyDateSelector.tsx"
severity: user-facing
source: enriched
---

# fix(task): fix dropdown going up on ct

[#5094](https://github.com/macro-inc/macro/pull/5094), merged 2026-07-22.

## Symptom

Property editor dropdown placement could be wrong within a clipped container.

## Root cause

`EditorPopover` used a virtual anchor but mounted into the nearest local portal, giving Floating UI the wrong clipping and offset context.

## Fix

`EditorPopover.tsx` returns to the default body portal. The property root enables viewport fitting, and the date selector makes its interior scrollable.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
