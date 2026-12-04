---
pr: 9031
title: "fix(whatsapp): drop the account-ban note from the connect card"
date: 2026-10-28
area: "whatsapp"
crates:
  - "web"
paths:
  - "apps/web/src/features/whatsapp-linked/components/account-card.tsx"
  - "apps/web/src/features/whatsapp-linked/views/whatsapp-page.test.tsx"
  - "apps/web/tests/functional/whatsapp-linked.spec.ts"
  - "docs/agent-guide/external.md"
severity: user-facing
source: backfilled
---

# fix(whatsapp): drop the account-ban note from the connect card

[#9031](https://github.com/macro-inc/macro/pull/9031), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The connect card warned that WhatsApp may restrict or ban accounts that
use an unofficial client. The product no longer shows that note.

## Fix

- Remove the note from the connect card.
- Update the page test, the functional spec and the External agent guide,
  which also still described a pairing switch the server no longer has.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/whatsapp-linked/views/whatsapp-page.test.tsx`
- `apps/web/tests/functional/whatsapp-linked.spec.ts`

## Prior art

_not recorded_
