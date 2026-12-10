---
pr: 555
title: "fix(email-compose): keep a phone reply's quote controls under its note"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/tests/email-e2e/ways-compose2-phone.spec.ts"
severity: user-facing
source: written
---

# fix(email-compose): keep a phone reply's quote controls under its note

[#555](https://github.com/macro-inc/macro-internal/pull/555).

## Symptom

On a phone, a forward's **Show forwarded message** sat at the bottom of the screen, far below the note and its signature, with empty space between them. A phone reply's quoted-text button (`⋯`) and **Show quoted text** sat in the same place. A user looking for the original under the note found nothing there.

## Root cause

The quote controls render after the composer's scroll area. macro-inc/macro#6708 put them there for desktop, where the scroll area is a capped `overflow-y-auto` box, so they stay anchored under it instead of scrolling with tall content. macro-inc/macro#8390 then opened replies and forwards in the full-screen phone composer, where the body is a `flex-1 overflow-visible` column that fills the screen. Below it is the bottom of the screen. The signature, attachments and a drafted reply's bar had moved inside the phone body; the quote controls had not.

## Fix

The two controls became one `QuoteControls` row. On a phone it renders inside the body right after the signature row, above a drafted reply's bar. That is desktop's order: note, signature, quote controls, then the footer. Desktop renders it where it did.

## How it was found

Found during the dev check of the saved-forward focus fix (#535) on a phone viewport. The phone reply's toggle was checked as the precedent and found to sit the same way, as a side effect of #8390 rather than a choice.

## Prevention

`ways-compose2-phone.spec.ts` opens a forward and a reply from the phone's thread dock. It measures the gap between the note and its quote control (under 120 px, room for a signature) and taps the control to show the original. Both cases fail on main, where the gap is most of the screen.

The order test for these rows (`reply-signature-order.test.tsx`, macro-inc/macro#8805) covered desktop only and was removed in macro-inc/macro#13001. A row added after the scroll area needs a phone check too: the phone body fills the screen.

## Prior art

- macro-inc/macro#8805: moved the signature preview above the quote controls and attachments, on desktop. The phone fix keeps the signature ahead of the controls.
- macro-inc/macro#10231: a row placed after a `flex-1` or capped column follows the container, not the content. Same mechanism here.
- macro-inc/macro#13688: a header change made with desktop in mind broke the phone toolbar. Same pattern of a desktop layout choice landing wrong on the phone.
