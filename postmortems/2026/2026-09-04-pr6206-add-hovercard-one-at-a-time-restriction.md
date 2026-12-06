---
pr: 6206
title: "fix(ui): add hovercard one-at-a-time restriction"
date: 2026-09-04
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/HoverCard.tsx"
  - "apps/web/src/features/property/extractors/PropertyIcon.tsx"
  - "apps/web/src/features/property/extractors/PropertyTooltip.tsx"
  - "apps/web/src/lib/core/component/HoverCard.tsx"
severity: user-facing
source: enriched
---

# fix(ui): add hovercard one-at-a-time restriction

[#6206](https://github.com/macro-inc/macro/pull/6206), merged 2026-09-04.

## Symptom

Multiple related rich hover cards could remain open at once.

## Root cause

The UI `HoverCard.tsx` wrapped the tooltip primitive with its own state instead of participating in the core hover-card coordination.

## Fix

The UI wrapper uses `CoreHoverCard` and forwards a `chokeGroup` option. Rich cards in the same group now share one open nested branch.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
