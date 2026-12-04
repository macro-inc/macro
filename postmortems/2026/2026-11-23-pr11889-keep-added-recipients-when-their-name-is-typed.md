---
pr: 11889
title: "fix(email-compose): keep added recipients when their name is typed again"
date: 2026-11-23
area: "email-compose"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/features/email-compose/browser-test/playwright.app.config.ts"
  - "apps/web/src/features/email-compose/browser-test/recipient-already-added.app.e2e.ts"
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys-fixture.tsx"
  - "apps/web/src/features/email-compose/components/compose-recipient-input.tsx"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "apps/web/src/lib/core/component/RecipientSourceControls.tsx"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(email-compose): keep added recipients when their name is typed again

[#11889](https://github.com/macro-inc/macro/pull/11889), merged 2026-11-23.

## Symptom

Typing the name of an existing email recipient and pressing Enter or Tab could remove that recipient.

## Root cause

The combobox listed selected people and highlighted a selected row on opening. Choosing it toggled the person out of the selection.

## Fix

`RecipientSelector` adds `markAlreadyAdded` for the composer. Added rows stay visible but disabled, and keyboard selection uses the first available option.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/browser-test/recipient-already-added.app.e2e.ts` covers keyboard and pointer behavior with existing recipients.

## Prior art

- [#9296](https://github.com/macro-inc/macro/pull/9296): Addressed incorrect Enter selection in the recipient field.
- [#8799](https://github.com/macro-inc/macro/pull/8799): Addressed committing typed recipients.
