---
pr: 13776
title: "fix(calendar): show the range banner above the grid on a phone"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/components/CalendarGridColumn.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/setup.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/setup.tsx"
severity: user-facing
source: written
---

## Symptom

On a phone, when the calendar showed dates it holds no events for (Month at December 2012, for example), the banner saying so sat under the floating bottom navigation, at y 802 to 836 of an 844px screen. It was behind the nav icons and couldn't be read in any language.

## Root cause

#11565 placed the setup banner and the range banner last in the calendar grid's column on a phone (`order-last`), next to the phone's New button. Later the phone's bottom chrome became a bar that floats over the end of the page. #11964 moved the setup banner above the grid but left the range banner on `order-last`, so it now sat under that bar. No test placed a banner in a phone's column: the setup fixture rendered the three banners in its own hand-written order, not the workspace's.

## Fix

The grid's column is one component, `CalendarGridColumn`: its banners (sync, range, setup), then the grid, on every device. The setup fixture renders that column, with a stand-in grid, and its phone page (`?phone`) puts it under a fixed bottom bar.

## How it was found

A dev walk of the setup banner's translation ([#13746](https://github.com/macro-inc/macro/pull/13746)) on a phone at Month, December 2012, showed the range banner's box behind the bottom navigation.

## Prevention

`setup.browser.e2e.ts`'s phone test checks that the range banner ends above the grid, and that the element at its center is the banner, not the bottom bar. It fails with `order-last` back on the banner and with the grid placed before the banners. The calendar guide now says to keep the grid's banners before the grid on every device, because a phone's bottom bar floats over the end of the column.

## Prior art

- [#11565](https://github.com/macro-inc/macro/pull/11565) put the phone banners last, next to the New button; this fix reverses that placement for the range banner.
- [#11964](https://github.com/macro-inc/macro/pull/11964) moved the setup banner above the grid on phones and left the range banner behind.
- [#10935](https://github.com/macro-inc/macro/pull/10935): the calendar sidebar's footer was hidden under the dock; the fix padded it by the bottom inset.
- [#7153](https://github.com/macro-inc/macro/pull/7153): email attachments sat under the mobile navigation; the fix kept the inset consistent across the view.
- [#4479](https://github.com/macro-inc/macro/pull/4479): call controls sat under the navigation; the fix padded the container that owns them.
- [#13085](https://github.com/macro-inc/macro/pull/13085): tablet notices measured the inset instead of assuming one.
