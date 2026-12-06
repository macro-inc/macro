---
pr: 14112
title: "fix(calendar): preserve grid clicks and teammate picker focus"
date: 2026-12-05
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/browser-test/axis.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/guest-view.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar-view/components/TeamOooMemberPicker.tsx"
  - "apps/web/src/features/calendar/browser-test/colors.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/menus.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/menus.tsx"
  - "apps/web/src/features/calendar/browser-test/team-ooo-picker.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar/utils/open-event-outside-press.ts"
  - "apps/web/src/features/calendar/utils/open-event-outside-press.test.ts"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
severity: user-facing
source: written
---

# fix(calendar): preserve grid clicks and teammate picker focus

[#14112](https://github.com/macro-inc/macro/pull/14112), pending merge.

## Symptom

The calendar browser fixtures failed on menu stacking, localized phone hours,
and Team out of office keyboard navigation. Some attempts also failed to load
event details, create an event after a dismissal, keep expanded details in the
viewport, or paint the per-calendar color.

## Root cause

Dismissal suppression could outlive its pointer gesture and consume a subsequent
press before the cleanup timer ran. The desktop teammate picker focused search
on open, then its selector focused search again after the user could have tabbed
to an action.

The menu test escaped a nested tree three times, which also closed the composer
host. Kobalte closed the whole tree on Escape before and after the surface
stacking change. Another test matched direct text on an item whose Organizer
label is in a child span. Its fixture overlapped the submenu with the trigger
as it opened, intercepting the hover. The axis test required a wider gutter
even when CI's fallback fonts fit within 46 px. The fixture Vite configurations omitted the
sandboxed-frame plugin, so dependency discovery could invalidate module URLs
during navigation. The details test could sample placement before Floating UI
finished shifting it. The guest editor fixture could press the grid before the
editor began handling outside presses. The color fixture also typed into the
hex field while the picker could still be assigning initial focus.

## Fix

Clear dismissal suppression on the next press and let the desktop teammate
popover own its initial focus. Scope the menu tests to the correct host and
accessible item, then overlap the people submenu once open. Test the localized
gutter's actual fit and alignment. Register
the fixture bundling plugin and reuse the existing resilient fixture loader.
Wait for the expanded popover to fit and for editor and color-picker autofocus
before interacting. Verify that the calendar color was saved and painted.

## How it was found

Browser failure logs showed the exact selectors, width, placement and paint
assertions. A cold local browser trace captured stale Vite module responses, and
an ordered pointer-event test reproduced the stale suppression. The teammate
picker regression lost focus on Select all when run without the autofocus fix.
With fallback fonts, both localized gutter cases passed the fit and alignment
checks and failed at the old width assertion. Releasing the delayed autofocus
between focusing the hex field and typing reproduced CI's exact color mismatch
on the old test. The revised test passed with the same timing.
[Failing workflow run](https://github.com/macro-inc/macro/actions/runs/47467795221)

## Prevention

The browser checks still hit-test both popup surfaces, check the gutter's padding
and day alignment, and assert the saved calendar color and its paint. The Team
out of office fixture advances its clock after Shift+Tab to check for stolen
focus. The suppression unit test sends a new press before the timer runs.

## Prior art

- The earlier gesture and nested picker fixes established that dismissal consumes one press. [#13073](https://github.com/macro-inc/macro/pull/13073), [#13087](https://github.com/macro-inc/macro/pull/13087)
- The stacking fixture and keyboard picker actions came from the earlier menu and Team out of office changes. [#13463](https://github.com/macro-inc/macro/pull/13463), [#13568](https://github.com/macro-inc/macro/pull/13568)
- The axis already sizes itself from its text and the color picker supports a saved per-calendar override. [#13791](https://github.com/macro-inc/macro/pull/13791), [#13209](https://github.com/macro-inc/macro/pull/13209)
