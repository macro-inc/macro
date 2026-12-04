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
source: enriched
---

# fix(whatsapp): drop the account-ban note from the connect card

[#9031](https://github.com/macro-inc/macro/pull/9031), merged 2026-10-28.

## Symptom

The WhatsApp connection card displayed an account-risk note that was removed from the product copy.

## Root cause

_not recorded_

## Fix

`account-card.tsx` removes the note. The External guide reflects the current connect flow.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/whatsapp-linked/views/whatsapp-page.test.tsx` and `apps/web/tests/functional/whatsapp-linked.spec.ts` remove assertions for the old copy.

## Prior art

None found.
