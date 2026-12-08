---
pr: 11354
title: "fix(email): reopen folded recipients on phone taps"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/views/compose-recipients.tsx"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/ways-compose1-phone.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): reopen folded recipients on phone taps

[#11354](https://github.com/macro-inc/macro/pull/11354), merged 2026-11-19.

## Symptom

Tapping a folded recipient summary on a phone could briefly open and then close the row without focusing its address field.

## Root cause

Focus arrived before click, and the focus handler activated the field and removed the summary button before click could focus the input.

## Fix

Keep the summary mounted on focus and activate the field on click in `compose-recipients.tsx`. Transfer focus with `triggerFocusInput` and only collapse the active recipient editor on blur.

## How it was found

_not recorded_

## Prevention

Enable the Gmail and Outlook phone coverage in `apps/web/tests/email-e2e/ways-compose1-phone.spec.ts`.

## Prior art

None found.
