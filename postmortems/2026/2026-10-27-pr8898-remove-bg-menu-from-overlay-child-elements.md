---
pr: 8898
title: "fix(ui): remove bg-menu from overlay child elements"
date: 2026-10-27
area: "ui"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
severity: user-facing
source: enriched
---

# fix(ui): remove bg-menu from overlay child elements

[#8898](https://github.com/macro-inc/macro/pull/8898), merged 2026-10-27.

## Symptom

Dropdown content could hide the inset bevel of a dark-mode overlay.

## Root cause

The base `DropdownGroup` and some picker children painted a background up to the overlay edge.

## Fix

Remove fill from `DropdownGroup` and the affected picker children. Clip the model catalog's sticky header background to its padding so the outer bevel remains visible.

## How it was found

_not recorded_

## Prevention

Record the edge-fill rule in `.agents/rules/web/design-system.md`.

## Prior art

None found.
