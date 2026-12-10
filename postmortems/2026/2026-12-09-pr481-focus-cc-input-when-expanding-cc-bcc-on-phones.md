---
pr: 481
title: "fix(email): focus Cc input when expanding Cc/Bcc on phones"
date: 2026-12-09
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/views/compose-recipients.tsx"
  - "apps/web/tests/email-e2e/ways-compose1-phone.spec.ts"
severity: user-facing
source: written
---

# fix(email): focus Cc input when expanding Cc/Bcc on phones

[#481](https://github.com/macro-inc/macro-internal/pull/481).

## Symptom

In the phone email composer, tapping the folded `Cc/Bcc, From:` row revealed the Cc, Bcc, and From fields without focusing any input, so a second tap into Cc was required before typing.

## Root cause

`expand()` in `apps/web/src/features/email-compose/views/compose-recipients.tsx` called `props.setShowCc(true)` and `props.setShowBcc(true)` without marking `cc` active or transferring focus into the mounted Cc input via `triggerFocusInput`.

## Fix

Updated `expand()` in `apps/web/src/features/email-compose/views/compose-recipients.tsx` to clear any pending collapse timer, call `setActiveField('cc')`, and invoke `triggerFocusInput` targeting the connected Cc input synchronously within the tap handler so focus transfers and iOS raises the keyboard.

## How it was found

Manual verification of the phone email composer on dev.

## Prevention

Updated `apps/web/tests/email-e2e/ways-compose1-phone.spec.ts` to assert that tapping `Cc/Bcc, From:` focuses the Cc input and accepts typed addresses directly without a second tap.

## Prior art

- [macro-inc/macro#11354](https://github.com/macro-inc/macro/pull/11354) (`postmortems/2026/2026-11-19-pr11354-reopen-folded-recipients-on-phone-taps.md`): used `setActiveField` and `triggerFocusInput` on folded recipient summary taps so focus transfers cleanly on phones.
- [macro-inc/macro#9287](https://github.com/macro-inc/macro/pull/9287) (`postmortems/2026/2026-11-01-pr9287-focus-the-cc-and-bcc-fields-their-buttons-reveal.md`): focused the Cc and Bcc fields when desktop reveal buttons opened them, without updating the phone `Cc/Bcc, From:` row.
