---
pr: 564
title: "fix(email-compose): let a phone reply's arrow show Bcc when Cc holds people"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/reply-recipient-fields.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-recipient-fields.ts"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "apps/web/tests/email-e2e/ledger/manifest/compose.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ways-compose2-phone.spec.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-10-pr564-let-a-phone-replys-arrow-show-bcc-when-cc-holds-people.md"
severity: user-facing
source: written
---

# fix(email-compose): let a phone reply's arrow show Bcc when Cc holds people

[#564](https://github.com/macro-inc/macro-internal/pull/564).

## Symptom

On a phone, a reply-all whose message had people in Cc opened with the arrow beside To pointing down and reading as expanded while Bcc was hidden. Tapping it did nothing visible, so Bcc could not be shown. Typing someone into Cc and tapping the arrow hid Bcc, and Bcc never came back. A reply with people only in Bcc had the same problem with Cc. The arrow also stayed active while the reply could not be edited.

## Root cause

The arrow counted as open whenever Cc or Bcc showed, and toggled both rows from that. A row holding recipients always shows, so with people in Cc the arrow was "open" for good. Every tap closed, and closing only hides empty rows, which left Bcc hidden. The icon, tooltip and `aria-expanded` all read the same value.

## Fix

- The arrow counts as open only once both rows show.
- Opening reveals the hidden row and puts the cursor in it. Closing still hides only empty rows.
- The icon, tooltip and `aria-expanded` follow the same value.
- The arrow is disabled with the composer, as the desktop Cc and Bcc buttons are.

## How it was found

The independent review of [#543](https://github.com/macro-inc/macro-internal/pull/543), which put the cursor in Cc when the arrow opens. It was then reproduced on dev on a phone viewport, both with a typed Cc and with a reply to a sent message that had Cc filled.

## Prevention

- `reply-recipient-fields.test.ts` covers three cases, which fail on main:
  - a reply-all that shows Bcc with focus, then hides and shows only Bcc;
  - a reply with only Bcc, where the arrow shows Cc;
  - a disabled composer.
- The phone e2e test taps the arrow after Cc holds someone. It checks that Bcc hides and then shows with the cursor in it, and which way the arrow points each time.
- The ledger's AC-076 proof line names only the break that was actually run.
