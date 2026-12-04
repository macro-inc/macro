---
pr: 13463
title: "fix(ui): resolve menu surfaces and nested stacking"
date: 2026-12-04
area: "ui"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/ui/components/CopyMenuItem.test.tsx"
  - "apps/web/src/components/ui/components/Dropdown.test.tsx"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/components/ui/foundations/surfaces.docs.tsx"
  - "apps/web/src/components/ui/utils/menuStack.ts"
  - "apps/web/src/features/block-fig/components/editor-menu.tsx"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/menus.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/menus.tsx"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/core/component/ContextMenu.tsx"
severity: user-facing
source: written
---

# fix(ui): resolve menu surfaces and nested stacking

[#13463](https://github.com/macro-inc/macro/pull/13463), pending merge.

## Symptom

Raised menus kept the ordinary menu background instead of following their
surrounding surface depth. Nested menus could appear below their parent,
including inside calendar popovers and editor menus.

## Root cause

`menu-surface` reset its background and controls to fixed menu tokens instead of
using the closest DOM Layer. A portal does not retain the opener's CSS ancestry.
The calendar composer also lacked a Layer around its portaled painted surface.

Parent and child menus independently chose portal hosts and reused equal
z-indices. Kobalte copies content z-index onto its transformed positioner, so
portal insertion order could put a child below its parent. Solid can move an open
portal without calling its content ref again, leaving a captured host stale.

## Fix

Resolve menu surface tokens from the closest DOM Layer, with the existing menu
fallback outside a Layer. Restore the composer's depth-3 Layer and retain the
separate native FullCalendar overflow treatment.

Share the actual portal host and effective z-index through `createMenuStack` for
Dropdown, ContextMenu, and raw Fig menus. Keep each child above its parent and
update both content and positioner. Observe portal attachment changes so an open
menu can move to a different host without leaving its submenus behind.

## How it was found

Visual reports and inspection of the shared surface styles, portal ancestry,
and Kobalte positioners identified the independent surface and stacking issues.
A failing host-movement regression exposed the stale-ref case.

## Prevention

Regression coverage added to existing Dropdown and CopyMenuItem test files checks
host inheritance, portal retargeting, delayed attachment, and menu interactions.
Added calendar browser fixtures cover nested overlap and reopening across overlay
hosts; their browser execution remains unverified. Shared web guidance distinguishes
DOM surface depth from portal stacking. Stylesheet compilation and the web build
check generated CSS, but do not replace visual verification.

## Prior art

- [#2990](https://github.com/macro-inc/macro/pull/2990): Give painted floating content its own Layer rather than relying on z-index.
- [#5456](https://github.com/macro-inc/macro/pull/5456): Portal context-menu children outside their parent content.
- [#7442](https://github.com/macro-inc/macro/pull/7442): Shared menu styling controls appearance across all menu callers.
- [#728](https://github.com/macro-inc/macro/pull/728): Keep popovers inside the enclosing modal's portal scope.
