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
source: backfilled
---

# fix(ui): remove bg-menu from overlay child elements

[#8898](https://github.com/macro-inc/macro/pull/8898), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Remove background fill from child elements that reach overlay edges, which was covering the dark-mode bevel inset on `menu-surface`.

**Changes:**
- Remove `bg-transparent` class from `Dropdown.Group` in AgentPicker and ModelCatalogPicker (the base component now has no background)
- Remove `bg-menu` class from loading state div in AgentPicker
- Remove `bg-menu` from base `DropdownGroup` component class
- Update design system rule FE-67 to clarify that child fills covering overlay edges hide the dark-mode bevel
- Add transparent border and `bg-clip-padding` to ModelCatalogMenu sticky header to preserve the menu's bevel visibility above the fill

**Implementation details:**
The `DropdownGroup` component previously applied `bg-menu` by default. This has been removed so that overlay content doesn't paint its own fill at the edges. The sticky header in ModelCatalogMenu uses `border-transparent` with `bg-clip-padding` to maintain the visual bevel while keeping the background contained.

https://claude.ai/code/session_01QNf2TR5nvz9bDawsJFXazB

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
