---
pr: 14948
title: "fix(crm): fix phone sheet backdrop dismiss and trunk-like area codes"
date: 2026-12-08
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/PickerSheet.tsx"
  - "apps/web/src/features/crm/components/phone-country-picker-mobile.tsx"
  - "apps/web/src/features/crm/core/phone.test.ts"
  - "apps/web/src/features/crm/core/phone.ts"
  - "apps/web/tests/functional/crm-phone-picker.spec.ts"
severity: user-facing
source: written
---

# fix(crm): fix phone sheet backdrop dismiss and trunk-like area codes

[#14948](https://github.com/macro-inc/macro/pull/14948).

## Symptom

Two user-facing defects in the CRM phone editor introduced in #14802:

1. On touch-capable viewports at tablet or desktop width (`isTouchDevice() && !isMobile()`), clicking the dimmed backdrop of the country `PickerSheet` with a mouse or trackpad dismissed both the sheet and the underlying `PhoneEditor` dialog, discarding the typed draft.
2. Opening, pasting, or typing trunk-free national numbers whose area code starts with the country's trunk digit (such as `+7` area codes `843`, `831`, and `846`, or `+375` `80x` numbers) displayed a scrambled national format with a bogus trunk prefix and a dangling final digit, even though E.164 saving still produced the canonical number.

## Root cause

1. `PickerSheet.Root` passed only `MobileDrawer.Content` — not its sibling `MobileDrawer.Overlay` — as `contentRef` to `Dialog`'s `additionalContentRef`, and cleared the ref synchronously when `open` flipped false before click bubbling and the close transition finished. On non-touch pointers, Kobalte's `DesktopDialog` runs outside-interaction checks synchronously on `pointerdown`; because the overlay was outside `additionalContentRef`, clicking it closed the parent dialog immediately.
2. `formatLocalPhoneDigits` in `apps/web/src/features/crm/core/phone.ts` accepted `AsYouType(country)`'s formatted output whenever `national !== digits && !ayt.getCallingCode()`, without checking whether `AsYouType` stripped the first digit of an already valid trunk-free national number as a trunk prefix (`ayt.getNumber()?.nationalNumber !== digits`).

## Fix

1. Replaced `PickerSheet.Root`'s `contentRef` prop with `surfaceRef`, attached to `<MobileDrawer.Portal>` (untracked so Solid's `Portal` effect never re-runs on caller prop reads, and cleared in `onCleanup` when the portal unmounts after slide-out). The parent `DesktopDialog` now counts both `MobileDrawer.Overlay` and `MobileDrawer.Content` as part of the nested surface without changing `Dialog.tsx` or any other `PickerSheet.Root` caller.
2. In `formatLocalPhoneDigits`, detected when `AsYouType(country)` stripped a leading trunk prefix while `parsePhoneNumberFromString('+<callingCode><digits>', country)` still validates all `digits` as the national number, falling back to international digit grouping while preserving explicit trunk prefixes (such as 11-digit Russian numbers starting with trunk `8`).

## How it was found

Found during post-merge code review of #14802 and reproduced locally with unit and Playwright tests.

## Prevention

- Added regression unit tests in `apps/web/src/features/crm/core/phone.test.ts` covering `+7` area codes `843`, `831`, and `846`, `+375` `80x` numbers, explicit trunk `8`, and normal Russian and US controls.
- Updated `apps/web/tests/functional/crm-phone-picker.spec.ts` to assert that mouse and touch backdrop dismissals on touch tablets close only the country sheet while preserving the phone dialog and draft, and that touch-tapping an unfiltered country option keeps the parent dialog open.

## Prior art

- [#8709](https://github.com/macro-inc/macro/pull/8709) (`postmortems/2026/2026-10-24-pr8709-keep-a-sheet-s-dismissing-tap-from-pressing-what.md`): added `swallowRestOfTap()` in `MobileDrawer.tsx`, which masked the bug for finger taps while leaving mouse/trackpad `pointerdown` outside-dismiss unhandled on Kobalte `DesktopDialog`.
- [#8839](https://github.com/macro-inc/macro/pull/8839) (`postmortems/2026/2026-10-26-pr8839-let-a-tap-inside-a-stacked-sheet-press-its.md`): waited for the drawer's closed state before swallowing taps so stacked sheets remain interactive.
- [#6975](https://github.com/macro-inc/macro/pull/6975) (`postmortems/2026/2026-09-25-pr6975-mobile-settings-sheet-survives-menu-dismissal.md`): guarded `MobileDrawer` outside-pointer dismissal so closing a portaled nested overlay does not dismiss the parent surface.
