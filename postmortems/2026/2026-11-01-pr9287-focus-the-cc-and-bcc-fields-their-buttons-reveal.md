---
pr: 9287
title: "fix(email-compose): focus the Cc and Bcc fields their buttons reveal"
date: 2026-11-01
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys.app.e2e.ts"
  - "apps/web/src/features/email-compose/primitives/cc-bcc-hotkeys.ts"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): focus the Cc and Bcc fields their buttons reveal

[#9287](https://github.com/macro-inc/macro/pull/9287), merged 2026-11-01.

## Symptom

Clicking Cc or Bcc in a new email revealed the field but sent subsequent typing to app shortcuts.

## Root cause

The reveal button unmounted without transferring focus to the newly mounted input.

## Fix

Extract `revealRecipientField` in `cc-bcc-hotkeys.ts` and call it from `compose-layout.tsx`. Move focus after the reveal in a microtask.

## How it was found

Chromium verification with the real hotkey root reproduced app shortcuts after clicking the buttons.

## Prevention

Add click-and-type coverage in `apps/web/src/features/email-compose/browser-test/recipient-hotkeys.app.e2e.ts`.

## Prior art

- [#8140](https://github.com/macro-inc/macro/pull/8140): added keyboard-driven reveal and focus in replies.
