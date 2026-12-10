---
pr: 737
title: "fix(crm): archive a company with one tap from a phone's row actions"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/crm-hide-action.tsx"
  - "apps/web/src/features/crm/crm-action-items.ts"
  - "apps/web/tests/functional/crm-list-archive.spec.ts"
  - "apps/web/tests/functional/crm-list-archive/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr737-archive-a-company-with-one-tap-from-a-phone-s-row-actions.md"
severity: user-facing
source: written
---

# fix(crm): archive a company with one tap from a phone's row actions

[#737](https://github.com/macro-inc/macro-internal/pull/737).

## Symptom

On a phone, on Companies, long-pressing a row, tapping Archive or Restore in its actions sheet and then tapping the confirmation's button did nothing the first time. No save was sent, and a second tap was needed. It reproduced every time in six tries on dev, with taps 0.5 to 3 s after the confirmation opened.

## Root cause

The phone actions sheet (`SoupEntityActionDrawer`) runs an item as `await action.onClick(); close();`. The CRM Archive and Restore item returned `executeWithSoup`'s promise, which resolves only once its confirmation closes, so the sheet stayed mounted under the confirmation. The sheet dismisses on an outside pointerdown. The first touch on the confirmation counted as outside: it closed the sheet, the drawer swallowed the rest of that tap, and the button never got its click.

## Fix

The hide action builds its own menu item, and the item opens the confirmation and returns (`fireAndForget`). The sheet now closes as the confirmation opens, as it already did for the CRM Merge item and the property editors, which open their dialogs from a menu item and return. The desktop menus already ran the item without waiting, so nothing changes there.

## How it was found

Found while walking the list's Archive progress on a phone on dev, with a touch script that timed the first tap on the confirmation. The drawer showed `lostpointercapture` and no `pointerup` or `click` for that tap.

## Prevention

The list-archive functional page now renders the real actions sheet with the hide action's item. A phone test there taps Archive in the sheet, taps the confirmation once and expects the save. With the item waiting on the confirmation, it sends no save and fails.

## Prior art

- macro #12916 (postmortem `2026-12-03-pr12916-close-menus-on-copy-and-check-standalone-copy.md`): phone action sheets close themselves when an item runs. A sheet left open under the next surface is the failure this repeats.
- macro #10878: a phone menu item that opens another surface runs while its menu is still mounted, so the menu's focus trap or dismissal interferes with the new surface. Same ordering as here.
- macro #6975 (postmortem `2026-09-25-pr6975-mobile-settings-sheet-survives-menu-dismissal.md`): `MobileDrawer`'s outside-tap handling mis-attributed taps around another overlay. Any change to that dismissal must keep its document-element ignore.
- macro #14452 (postmortem `2026-12-07-pr14452-open-a-row-on-the-first-tap-after-a-long-press.md`): a different "first tap does nothing" after the same long-press sheet, caused by `stopPropagation()` starving the list's touch tracking.
- The shared drawer still treats a tap within about 150 ms of the confirmation opening as outside, while the sheet plays its exit animation. That is left to the shared drawer.
