---
pr: 576
title: "fix(calendar): keep the grid and floating cards clear of desktop prompts"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar/primitives/create-calendar-panel-placement.test.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-panel-placement.ts"
  - "apps/web/src/lib/core/component/Toast/Toast.test.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "apps/web/src/lib/core/component/Toast/desktop-prompt-reach.test.ts"
  - "apps/web/src/lib/core/component/Toast/desktop-prompt-reach.ts"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/toasts.md"
  - "postmortems/2026/2026-12-10-pr576-keep-the-grid-and-floating-cards-clear-of-desktop-prompts.md"
severity: user-facing
source: written
---

# fix(calendar): keep the grid and floating cards clear of desktop prompts

[#576](https://github.com/macro-inc/macro-internal/pull/576).

## Symptom

On desktop, while a persistent prompt such as **Enable notifications** showed in the bottom-right corner, it covered the event composer's **Create event** button so clicks landed on the card, and dragging an event onto the bottom-right area of the calendar grid snapped it back without saving or showing an error.

## Root cause

`ToastRegion` renders desktop persistent prompts in a fixed bottom-right stack at `z-toast-region` (250). Neither the calendar grid container (`CalendarPageContent` in `Workspace.tsx`) nor `createCalendarPanelPlacement` reserved space for that stack. Floating composers and event details (`z-modal`, 110) anchored near the bottom-right put their footers underneath the prompt card, and FullCalendar's drag hit-tester checks `elementFromPoint`, which hit the prompt card and rejected drops over covered grid cells.

## Fix

Added a settled `desktopPromptReach` signal and `desktopPromptBottomInset` helper (`apps/web/src/lib/core/component/Toast/desktop-prompt-reach.ts`) matching the `mobilePromptReach` pattern. `ToastRegion` publishes the settled `{ bottom, right }` viewport footprint once animations finish while `prompt-region` or `reminder-region` shows a card, and resets to zero otherwise (transient toasts alone do not trigger it). `CalendarPageContent` reserves bottom margin when the outer calendar host pane overlaps the prompt horizontally so the grid and agenda end 12px above the card, and `createCalendarPanelPlacement` subtracts the prompt clearance from `visibleBounds` so floating composers and event details stay at least 16px above it.

## How it was found

A desktop dev walk at 1600x900 with the **Enable notifications** prompt visible: clicking **Create event** hit the prompt card, and dropping a dragged event under the card snapped back silently.

## Prevention

Unit tests in `apps/web/src/lib/core/component/Toast/desktop-prompt-reach.test.ts`, `apps/web/src/lib/core/component/Toast/Toast.test.tsx`, and `apps/web/src/features/calendar/primitives/create-calendar-panel-placement.test.ts` cover settled desktop prompt measurement, transient-toast isolation, split-pane overlap checks, and floating composer/event-details clearance across 1280x800, 1440x900, 1600x900, and 1920x1080 viewports. `docs/agent-guide/calendar.md` and `docs/agent-guide/toasts.md` document the desktop prompt reach contract.

## Prior art

- [#243](https://github.com/macro-inc/macro-internal/pull/243) `postmortems/2026/2026-12-07-pr243-let-a-channels-latest-messages-scroll-clear-of-the-phone-prompt.md`: used `mobilePromptReach` for channel messages and Jump to latest on phones, naming the desktop corner as separate work.
- [#568](https://github.com/macro-inc/macro-internal/pull/568) `postmortems/2026/2026-12-10-pr568-stop-reserving-phone-prompt-room-while-keyboard-is-open.md`: extracted `channelScrollInsets` over `mobilePromptReach` and dropped the inset when the virtual keyboard covered the prompt.
- [#13773](https://github.com/macro-inc/macro/pull/13773) `postmortems/2026/2026-12-04-pr13773-let-phone-settings-rows-scroll-out-from-under-the-prompt.md`: introduced the settled `mobilePromptReach` signal in `ToastRegion` and kept geometry off `<html>`.
- [#8840](https://github.com/macro-inc/macro/pull/8840) `postmortems/2026/2026-10-26-pr8840-remove-the-prompt-region-s-body-has-rule-that.md`: removed the `body:has(...)` rule that previously hid prompts over popovers and composers because it lagged typing across the app.
- [#8707](https://github.com/macro-inc/macro/pull/8707) and [#8735](https://github.com/macro-inc/macro/pull/8735): earlier prompt-hiding attempts over desktop popovers, RSVP rows, and composers before #8840 removed `body:has(...)`.
