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
source: enriched
---

# fix(calendar): correct loading, navigation, settings and layout

[#12538](https://github.com/macro-inc/macro/pull/12538), merged 2026-12-01.

## Symptom

Calendar navigation remounted the live calendar, fast touch scrolling could outrun previews, and loading and loaded Agenda rows differed in size. Drawer focus could also move already visible fields.

## Root cause

Navigation swapped differently sized frames, and the Agenda skeleton and Month overflow used independent layout measurements. The focus handler scrolled visible fields.

## Fix

Reuse Agenda geometry and size Month overflow per day. Retain the live calendar through navigation, improve touch frame handling, and scroll only to reveal covered inputs.

## How it was found

_not recorded_

## Prevention

Updated calendar layout, drawer focus, and pager cases in `calendar-view.test.tsx`, `focusPopoverInput.test.ts`, and `SnapPager.test.ts`.

## Prior art

None found.
