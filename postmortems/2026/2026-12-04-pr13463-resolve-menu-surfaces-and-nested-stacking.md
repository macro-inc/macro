---
pr: 13463
title: "fix(ui): resolve menu surfaces and nested stacking"
date: 2026-12-04
area: "ui"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/docs/design-system-reference.md"
  - "apps/web/src/components/date-time-range/DesktopCalendarTime.tsx"
  - "apps/web/src/components/date-time-range/date-field.tsx"
  - "apps/web/src/components/date-time-range/time-input.tsx"
  - "apps/web/src/components/timezone-select/TimezoneSelect.tsx"
  - "apps/web/src/components/ui/components/ChipCombobox.tsx"
  - "apps/web/src/components/ui/components/CopyMenuItem.test.tsx"
  - "apps/web/src/components/ui/components/DatePicker.tsx"
  - "apps/web/src/components/ui/components/Dropdown.test.tsx"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/components/ui/components/HoverCard.tsx"
  - "apps/web/src/components/ui/components/Layer.tsx"
  - "apps/web/src/components/ui/components/Select.tsx"
  - "apps/web/src/components/ui/components/Surface.tsx"
  - "apps/web/src/components/ui/foundations/surfaces.docs.tsx"
  - "apps/web/src/components/ui/index.ts"
  - "apps/web/src/components/ui/utils/menuStack.ts"
  - "apps/web/src/features/block-fig/components/editor-menu.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/calendar-view/components/TeamOooMemberPicker.tsx"
  - "apps/web/src/features/calendar-view/views/booking-links-section.tsx"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/menus.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/menus.tsx"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/components/calendar-color-picker.tsx"
  - "apps/web/src/features/calendar/components/composer/EventDateField.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/ComposerGuestSelect.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopDateGroup.tsx"
  - "apps/web/src/features/calendar/components/composer/guests/ComposerGuests.tsx"
  - "apps/web/src/features/calendar/components/composer/when/DesktopWhen.tsx"
  - "apps/web/src/features/calendar/components/month-picker/MonthPickerPopover.tsx"
  - "apps/web/src/features/property/editors/popover/EditorPopover.tsx"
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

The initial Layer fix still pinned shared menus to depth 2 and left raw popovers
at the opener's depth. Inside a depth-3 composer these surfaces appeared below
or level with their card. Solid retains provider context through portals, but
CSS alone cannot advance from that logical parent.
Parent and child menus independently chose portal hosts and reused equal
z-indices. Kobalte copies content z-index onto its transformed positioner, so
portal insertion order could put a child below its parent. Solid can move an open
portal without calling its content ref again, leaving a captured host stale.

## Fix

Resolve menu surface tokens from a portaled `MenuLayer`, which advances one
step from the opener's Solid Layer context and clamps at depth 4. Honor explicit
depth overrides and preserve depth 2 outside any Layer. Apply this contract to
Dropdown content frames, ContextMenu, Fig menus, and calendar/date-time raw
popovers. Retain depth-3 composer/details cards and native FullCalendar overflow.

| Opener | Menu | Submenu |
| --- | --- | --- |
| Page Layer 0 | 1 | 2 |
| Page Layer 1 | 2 | 3 |
| Composer or details card 3 | 4 | 4 |
| No Layer | 2 | 3 |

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
Reactive portal-depth regression coverage checks composer-to-page changes,
explicit overrides, no-Layer fallback, and submenu clamping. Browser fixtures
also compare menu material against each resolved depth.
Added calendar browser fixtures cover nested overlap and reopening across overlay
hosts; their browser execution remains unverified. Shared web guidance distinguishes
DOM surface depth from portal stacking. Stylesheet compilation and the web build
check generated CSS, but do not replace visual verification.

## Prior art

- [#2990](https://github.com/macro-inc/macro/pull/2990): Give painted floating content its own Layer rather than relying on z-index.
- [#5456](https://github.com/macro-inc/macro/pull/5456): Portal context-menu children outside their parent content.
- [#7442](https://github.com/macro-inc/macro/pull/7442): Shared menu styling controls appearance across all menu callers.
- [#728](https://github.com/macro-inc/macro/pull/728): Keep popovers inside the enclosing modal's portal scope.
