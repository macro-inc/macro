---
pr: 479
title: "fix(email): hide Cc and Bcc buttons in reply envelope when rows are open"
date: 2026-12-09
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/reply-recipient-fields.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-recipient-fields.ts"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "apps/web/tests/email-e2e/compose-reply.spec.ts"
severity: user-facing
source: written
---

# fix(email): hide Cc and Bcc buttons in reply envelope when rows are open

[#479](https://github.com/macro-inc/macro-internal/pull/479).

## Symptom

Expanding the envelope of a Reply all (or a reply draft with existing Cc or Bcc recipients) still displayed the `Cc` (or `Bcc`) reveal button in the From header while the corresponding recipient row was already visible.

## Root cause

`apps/web/src/features/email-compose/views/reply-envelope.tsx` rendered the Cc and Bcc rows for `showCc() || props.values().cc.length > 0` (and the Bcc equivalent), but gated the reveal buttons on `!showCc()` and `!showBcc()` alone. When Cc or Bcc recipients were prefilled without toggling `showCc`/`showBcc`, the row opened while the button stayed visible.

## Fix

Derived `isCcVisible` and `isBccVisible` on `createReplyRecipientFields` (`apps/web/src/features/email-compose/primitives/reply-recipient-fields.ts`) and used them for both the rows and the reveal buttons in `reply-envelope.tsx`, matching `compose-layout.tsx`.

## How it was found

Manual verification of Reply all in the dev web app.

## Prevention

Added unit coverage in `apps/web/src/features/email-compose/primitives/reply-recipient-fields.test.ts` and a browser e2e assertion in `apps/web/tests/email-e2e/compose-reply.spec.ts` verifying that expanding a Reply all envelope hides the `Cc` button while keeping `Bcc` visible.

## Prior art

- [macro-inc/macro#9287](https://github.com/macro-inc/macro/pull/9287) (`postmortems/2026/2026-11-01-pr9287-focus-the-cc-and-bcc-fields-their-buttons-reveal.md`): aligned `compose-layout.tsx` reveal buttons with `isCcVisible` / `isBccVisible` and focus transfer, without updating `reply-envelope.tsx`.
- [macro-inc/macro#8140](https://github.com/macro-inc/macro/pull/8140) (`postmortems/2026/2026-10-18-pr8140-open-cc-and-bcc-from-the-keyboard-in-replies.md`): added Cc/Bcc reveal shortcuts for replies while keeping `showCc`/`showBcc` separate from prefilled recipient lists.
