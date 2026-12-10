---
pr: 543
title: "fix(email-compose): put the cursor in Cc when a phone reply's arrow opens Cc/Bcc"
date: 2026-12-10
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/reply-recipient-fields.ts"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "apps/web/tests/email-e2e/ways-compose2-phone.spec.ts"
severity: user-facing
source: written
---

# fix(email-compose): put the cursor in Cc when a phone reply's arrow opens Cc/Bcc

[#543](https://github.com/macro-inc/macro-internal/pull/543).

## Symptom

In a reply on a phone, tapping the arrow beside the To field showed the Cc and Bcc rows but left focus on the arrow, so a second tap into Cc was needed before typing. Screen readers announced the arrow as an unnamed button.

## Root cause

`toggleMobileDrawerCcBcc` in `apps/web/src/features/email-compose/primitives/reply-recipient-fields.ts` only flipped the rows' visibility. #481 fixed the same gap in the new-email composer's `expand()`, which the reply's arrow doesn't share. The arrow in `reply-envelope.tsx` had a `tooltip` but no `aria-label`, and the tooltip names nothing while it is closed.

## Fix

Opening the rows now calls `triggerFocusInput` on the connected Cc field synchronously inside the tap, so focus moves and iOS keeps the keyboard up; closing them moves nothing. The arrow is named `Cc/Bcc`, and its existing `aria-expanded` says whether the rows are open.

## How it was found

A dev walk of the #481 fix on a phone viewport tried the same control in a reply.

## Prevention

`ways-compose2-phone.spec.ts` now finds the arrow by its accessible name and asserts the cursor lands in Cc each time the arrow opens the rows, typing the address through the keyboard instead of tapping the field. A unit test in `reply-recipient-fields.test.ts` covers the focus, including a Cc field left behind by an earlier close.

## Prior art

- [#481](https://github.com/macro-inc/macro-internal/pull/481) (`postmortems/2026/2026-12-09-pr481-focus-cc-input-when-expanding-cc-bcc-on-phones.md`): the same fix for the new-email composer's `Cc/Bcc, From:` row; this applies it to the reply's arrow.
- [macro-inc/macro#9287](https://github.com/macro-inc/macro/pull/9287) (`postmortems/2026/2026-11-01-pr9287-focus-the-cc-and-bcc-fields-their-buttons-reveal.md`): focused the fields the desktop Cc and Bcc buttons reveal, without the phone layout.
- [macro-inc/macro#11354](https://github.com/macro-inc/macro/pull/11354) (`postmortems/2026/2026-11-19-pr11354-reopen-folded-recipients-on-phone-taps.md`): move focus with `triggerFocusInput` inside the tap on phones.
