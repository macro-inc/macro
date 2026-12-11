---
pr: 935
title: "fix(crm): keep early typing and add Cancel in a person's company sheet on phones"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/PickerSheet.tsx"
  - "apps/web/src/features/crm/components/contact-company-property.tsx"
  - "apps/web/src/lib/core/directive/focusInput.test.ts"
  - "apps/web/src/lib/core/directive/focusInput.ts"
  - "apps/web/tests/functional/crm-contact-email.spec.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): keep early typing and add Cancel in a person's company sheet on phones

[#935](https://github.com/macro-inc/macro-internal/pull/935).

## Symptom

On an iPhone, letters typed within about a second of opening a person's company sheet were lost; the search came up empty. Separately, on a phone or tablet, the company dialog of a person whose company can be removed but not switched had **Remove company** and no **Cancel**, unlike every other person's company sheet.

## Root cause

The tap that opens the sheet runs `triggerFocusInput`. On iOS it focuses a hidden stand-in input inside the tap, so the keyboard rises, then moves focus to the real search once it mounts. The company search lives inside `PickerSheet.Body`, which mounts only after the slide ends, and then behind a Suspense while the companies load. Letters typed in that window went into the stand-in, which was removed with its text when focus moved. Sheets whose search sits outside the body mount it with the sheet, so their window is a frame.

The read-only case renders a plain touch `Dialog` instead of the picker sheet with its Cancel/Done header, and nothing gave it a way out except the backdrop.

## Fix

`triggerFocusInput` takes an opt-in `carryTypedText`. When the search appears while the stand-in still holds focus, the typed text is handed to the empty search, with the caret at the end and an `input` event. `PickerSheet.Root` passes the option through, and only the person's company sheet turns it on, so other sheets are unchanged. The check runs when the search appears, so a sheet cancelled before its search mounted never fills the next one. The touch read-only dialog gets **Cancel** before **Remove company**, in the phone confirmation drawer's order.

## How it was found

The #918 dev walk, on a phone viewport.

## Prevention

`focusInput.test.ts` checks three things:
- Stand-in text reaches the search when asked, and nothing changes otherwise.
- A field that already has text is left alone.
- Only the latest opening's text is carried.

The carry and latest-opening tests fail without the fix. In `crm-contact-email.spec.ts`, the phone and tablet Show details tests check that Cancel closes the read-only company dialog; they fail on the previous code.

## Prior art

- #10878 (rename keyboard): introduced the stand-in hand-off to a field that mounts after the tap; it did not cover text typed in the gap.
- #9157 (PickerSheet): mounts the body after the slide so long lists don't stall it, which is what opens the gap for a search inside the body.
- #3022, #543, #481: the focus that raises the iOS keyboard must happen inside the tap, so the stand-in stays and the fix hands over its text instead.
- #516 (record value sheets): the drawer's initial focus decides where focus lands; this sheet keeps focus on the stand-in by preventing it.
- #9638 (company property): introduced the touch read-only dialog without a Cancel.
