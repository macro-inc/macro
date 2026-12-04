---
pr: 12538
title: "fix(calendar): correct loading, navigation, settings and layout"
date: 2026-12-01
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - ".agents/rules/web/ui-primitives.md"
  - "apps/web/src/components/app/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/split-layout/utils/focusPopoverInput.test.ts"
  - "apps/web/src/components/date-time-range/DesktopCalendarTime.tsx"
  - "apps/web/src/components/date-time-range/PhoneClockControls.tsx"
  - "apps/web/src/components/date-time-range/TimeWheel.tsx"
  - "apps/web/src/components/date-time-range/time-input.test.tsx"
  - "apps/web/src/components/date-time-range/time-options.ts"
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/components/ui/components/Input.tsx"
  - "apps/web/src/components/ui/components/InputGroup.tsx"
  - "apps/web/src/components/ui/components/SnapPager/README.md"
  - "apps/web/src/components/ui/components/SnapPager/SnapPager.test.ts"
  - "apps/web/src/components/ui/components/SnapPager/SnapPager.tsx"
  - "apps/web/src/components/ui/components/TextField.tsx"
  - "apps/web/src/features/calendar-view/calendar-view.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar-view/components/Header.test.tsx"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar-view/components/header.css"
  - "apps/web/src/features/calendar-view/components/month/MonthGrid.tsx"
  - "apps/web/src/features/calendar-view/components/month/month-grid.css"
  - "apps/web/src/features/calendar-view/core/phone-month-layout.ts"
  - "apps/web/src/features/calendar-view/views/CalendarMainSkeleton.tsx"
  - "apps/web/src/features/calendar-view/views/agenda/AgendaWindow.tsx"
  - "apps/web/src/features/calendar-view/views/agenda/AgendaWindowList.tsx"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerHost.tsx"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-grid-axis.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.test.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-parts.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-bars.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/availability/CopyAvailabilityDialog.test.tsx"
  - "apps/web/src/features/calendar/availability/CopyAvailabilityDialog.tsx"
  - "apps/web/src/features/calendar/availability/time-controls.tsx"
  - "apps/web/src/features/calendar/availability/time-options.ts"
  - "apps/web/src/features/calendar/availability/time-settings.tsx"
  - "apps/web/src/features/calendar/calendar-light-grid.css"
  - "apps/web/src/features/calendar/calendar-month.css"
  - "apps/web/src/features/calendar/calendar-phone-grid.css"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/components/CalendarPageRenderer.tsx"
  - "apps/web/src/features/calendar/components/CalendarPagerContext.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarPagerContext.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.tsx"
  - "apps/web/src/features/calendar/components/EventContent.test.tsx"
  - "apps/web/src/features/calendar/components/EventRsvpScopeDialog.tsx"
  - "apps/web/src/features/calendar/components/LightCalendarGrid.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.tsx"
  - "apps/web/src/features/calendar/components/agenda/AgendaEventRow.tsx"
  - "apps/web/src/features/calendar/components/agenda/AgendaSkeleton.tsx"
  - "apps/web/src/features/calendar/components/calendar-color-picker.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerDeclineMessage.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerDescriptionEditor.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerLocation.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerTitle.tsx"
  - "apps/web/src/features/calendar/components/composer/phone-menu/PhoneMenuChoice.tsx"
  - "apps/web/src/features/calendar/components/composer/phone-menu/PhoneMenuTrigger.tsx"
  - "apps/web/src/features/calendar/components/composer/when/WhenTime.tsx"
  - "apps/web/src/features/calendar/components/composer/when/WhenTimeOptions.tsx"
  - "apps/web/src/features/calendar/core/light-grid.ts"
  - "apps/web/src/features/calendar/core/page-range.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-hotkeys.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-team-ooo.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-team-ooo.ts"
  - "apps/web/src/features/calendar/primitives/agenda-window.ts"
  - "apps/web/src/features/calendar/primitives/create-agenda-navigation.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-panel-placement.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-panel-state.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/features/calendar/utils/preferences.ts"
  - "apps/web/src/features/calendar/views/availability-time-settings.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/PhoneTime.tsx"
  - "apps/web/src/features/calendar/views/mobile/availability-time-settings.tsx"
  - "apps/web/src/features/scheduling/calendar-actions.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/fullcalendar-solid/FullCalendar.test.tsx"
  - "apps/web/src/lib/fullcalendar-solid/FullCalendar.tsx"
  - "docs/agent-guide/calendar.md"
  - "rules/ast-grep/tsx-no-device-composition.yml"
severity: user-facing
source: backfilled
---

# fix(calendar): correct loading, navigation, settings and layout

[#12538](https://github.com/macro-inc/macro/pull/12538), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Agenda loading did not match loaded rows, and Month reserved overflow space across entire weeks. Drawer focus moved visible fields, pointer interactions showed focus rings, and calendar settings used inconsistent controls.

Navigation recreated the live calendar and swapped differently sized previews into place. Fast touch momentum could outrun laid-out frames. Desktop header and sidebar controls also lacked consistent hierarchy and pane-width behavior.

## Fix

- Use shared Agenda skeleton parts at loaded row geometry and budget Month overflow per day, including host-only resizing.
- Reveal only covered drawer fields; retain component-owned keyboard focus without pointer/touch rings.
- Compose inline phone settings from existing sheet and composer parts, removing the three generic inline wrappers. Share event clock controls with every availability time field.
- Direction-lock horizontal wheel paging while preserving vertical trackpad scrolling and quiet native settlement.
- Render exactly one real grid per recycled pager slot, retaining each FullCalendar engine for date changes and event loading. Replace engines only at view-type boundaries and remove all projected-grid and geometry-sharing code. Switch commands immediately with a cancellable 140ms slide/fade, honoring reduced motion.
- Keep all seven real frames laid out and clamp touch overshoot while extending pages and prefetch during motion. Stabilize selection and option identities so navigation does not reset unchanged calendar options.
- Bound floating composers to the visible calendar pane using library flip/shift and collision padding.
- Remove mini-calendar event dots and occurrence reads, retaining date and range markers.
- Restore pinned occurrence identity through split entry-state captors, retaining pending restoration until unpin or authoritative deletion.
- Compact phone Month and Week events with existing text tokens and shared overflow measurements.
- Nest calendar accounts and team member calendars with shared sidebar branches. Persist disclosures and bounded member choices; reuse the assignee people picker with stable ordering while open. Omit upcoming content when no teammates are chosen.
- Honor the selected week start in Week, Month, mini-calendar, and Agenda ranges.
- Use one navigation-first desktop header with pane-width collapse, the existing Booking links dropdown before view controls, no disabled-search lane, and matching loading geometry. Keep phone header composition unchanged.
- Extend existing regression suites and update calendar guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/utils/focusPopoverInput.test.ts`
- `apps/web/src/components/date-time-range/time-input.test.tsx`
- `apps/web/src/components/ui/components/SnapPager/SnapPager.test.ts`
- `apps/web/src/features/calendar-view/calendar-view.test.tsx`
- `apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx`
- `apps/web/src/features/calendar-view/components/Header.test.tsx`
- `apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.test.tsx`
- `apps/web/src/features/calendar/availability/CopyAvailabilityDialog.test.tsx`
- `apps/web/src/features/calendar/components/CalendarPagerContext.test.tsx`
- `apps/web/src/features/calendar/components/CalendarViewContext.test.tsx`
- `apps/web/src/features/calendar/components/EventContent.test.tsx`
- `apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.test.tsx`
- `apps/web/src/features/calendar/hooks/use-team-ooo.test.tsx`
- `apps/web/src/lib/fullcalendar-solid/FullCalendar.test.tsx`

## Prior art

_not recorded_
