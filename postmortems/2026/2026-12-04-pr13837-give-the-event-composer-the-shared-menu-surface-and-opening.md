---
pr: 13837
title: "fix(calendar): give the event composer the shared menu surface and opening"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/composer-surface.css"
  - "apps/web/src/features/calendar/views/composer/CalendarDesktopPlacement.tsx"
  - "docs/agent-guide/calendar.md"
  - "rules/ast-grep-tests/__snapshots__/tsx-overlay-canonical-surface-snapshot.yml"
  - "rules/ast-grep-tests/tsx-overlay-canonical-surface-test.yml"
  - "rules/ast-grep/tsx-overlay-canonical-surface.yml"
severity: user-facing
source: written
---

# fix(calendar): give the event composer the shared menu surface and opening

[#13837](https://github.com/macro-inc/macro/pull/13837), merged 2026-12-04.

## Symptom

The desktop event composer looked unlike the app's other menus and dialogs. It had a weak drop shadow, no ring, and a light outline of its own in dark mode. It popped open without an animation, and there was extra space above its title.

## Root cause

`CalendarComposerSurface` used `menu-surface` and also set `shadow-lg` through `classList`. Core utilities outrank `@utility` classes, so that shadow replaced the shared ring, inset edges and ambient shadow. `composer-surface.css` drew a dark-mode outline on the floating surface and on the dialog host. When pinned, the card's `border-r` never drew (glass zeroes borders) and `shadow-none` removed the ring, so it had no edge except that outline. The popover had no opening animation, and `CalendarDesktopPlacement`'s `gap-4` sat between the header row and the fields.

## Fix

The composer keeps `menu-surface` untouched, floating and pinned. Both outline selectors for desktop are removed. A card that opens floating uses `menu-open-animation`, and the gap under the header is gone.

## How it was found

A colleague's design feedback compared the composer to the app's menus.

## Prevention

The ast-grep rule `tsx-overlay-canonical-surface` (FE-67) checked only `class`, so a shadow in `classList` got past it. It now also checks `classList`, and a rule test covers both.

## Prior art

- [#8898](https://github.com/macro-inc/macro/pull/8898): a fill on content at the overlay's edge hid `menu-surface`'s dark-mode bevel; the same override class of bug.
- [#7442](https://github.com/macro-inc/macro/pull/7442): menus lost their light-mode shadow; change shadows inside the shared utility, never per caller.
- [#7502](https://github.com/macro-inc/macro/pull/7502): the glass rim and shadow on menus were lost once before to a styling change.
- [#7836](https://github.com/macro-inc/macro/pull/7836): hand-rolled menu borders, fills and shadows were folded into `menu-surface`.
- [#8507](https://github.com/macro-inc/macro/pull/8507): a cleanup swapped the shared glass surface for flat custom ones; restore the shared surface, not a look-alike.
