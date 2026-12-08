---
pr: 14870
title: "fix(calendar): focus selected scope option in recurring RSVP dialog"
date: 2026-12-08
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/EventRsvpScopeDialog.test.tsx"
  - "apps/web/src/features/calendar/components/EventRsvpScopeDialog.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): focus selected scope option in recurring RSVP dialog

[#14870](https://github.com/macro-inc/macro/pull/14870).

## Symptom

On desktop, replying Yes, Maybe, or No to a recurring event opened the "RSVP to recurring event" dialog with focus on its top-left close button, causing its "Close RSVP" tooltip to appear immediately and cover the "This event" option until focus moved. Pressing Enter while a scope option was focused also did not confirm the selection.

## Root cause

`EventRsvpScopeDialog` placed `Dialog.CloseButton` with a `tooltip` in the dialog header ahead of the scope `RadioGroup` and passed no `onOpenAutoFocus` handler to `Dialog`. Kobalte's default `onOpenAutoFocus` focused the first tabbable control in `Dialog.Content` (the close button), opening its tooltip on focus. The radio group also had no `Enter` handler to submit the selected scope.

## Fix

`EventRsvpScopeDialog.tsx` overrides desktop `Dialog` `onOpenAutoFocus` to prevent Kobalte's default focus and focus the checked radio input inside `RadioGroup` (`preventScroll: true`), falling back to the first radio input. Both desktop and mobile radio groups also call `onConfirm` on unmodified, non-repeating, non-composing, non-prevented `Enter`. `docs/agent-guide/calendar.md` records this behavior.

## How it was found

Observed during a desktop Week-view walkthrough when replying to an occurrence of a repeating event, then reproduced in an unmocked unit test.

## Prevention

Added unmocked Vitest regression tests in `apps/web/src/features/calendar/components/EventRsvpScopeDialog.test.tsx` asserting that desktop initial focus lands on the selected scope radio (`This event` or `All events`) rather than `Close RSVP`, and that unmodified `Enter` confirms while repeated `Enter` and `Shift+Enter` do not.

## Prior art

- [#8585](https://github.com/macro-inc/macro/pull/8585) `postmortems/2026/2026-10-22-pr8585-show-tooltips-on-event-details-actions.md`: Added the `Close RSVP` tooltip to `EventRsvpScopeDialog`'s close button without moving initial dialog focus off it.
- [#7804](https://github.com/macro-inc/macro/pull/7804) `postmortems/2026/2026-10-12-pr7804-focus-the-name-field-when-the-api-key-and-new-tag.md`: Overrode Kobalte `Dialog`'s `onOpenAutoFocus` to keep initial focus off a header close button and onto the primary control.
- [#13278](https://github.com/macro-inc/macro/pull/13278) `postmortems/2026/2026-12-03-pr13278-merge-review-keyboard-focus-and-restoring.md`: Updated shared `RadioGroup` so only the checked radio remains a tab stop inside dialog focus traps.
