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
source: backfilled
---

# fix(email): reopen folded recipients on phone taps

[#11354](https://github.com/macro-inc/macro/pull/11354), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A tap on a phone's folded recipient summary can focus the button before
its click. The recipient row treats that focus as editing and removes
the button. The input mounts briefly without receiving focus, and the
row folds again.

## Fix

- Keep a folded summary mounted until its click opens the row. Use the
  shared focus helper to transfer focus to the address input.
- Collapse a recipient row on blur when it owns the active editor.
- Enable the phone regression for Gmail and Outlook. It checks that the
  To input receives focus, adds another address, and verifies both
  recipients in the sent copy. Update the coverage ledger and Mail
  walkthrough.

The sent-copy check compares the exact two addresses in either order.
On main's bundle (`1a9a761f22f`), all 96 attempts failed at the To-focus
assertion. On the fixed bundle (`aaef62b810a`), all 96 passed with the final
test at `4b13497e2ec`. Each batch ran 48 times per provider with two
Chromium workers and zero retries.

Created with GPT-6.2 Sol in Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/ways-compose1-phone.spec.ts`

## Prior art

_not recorded_
