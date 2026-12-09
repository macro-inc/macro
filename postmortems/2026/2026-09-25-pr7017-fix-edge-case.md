---
pr: 7017
title: "fix(email): fix edge case"
date: 2026-09-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/from-inbox-selector.tsx"
  - "apps/web/src/features/email-compose/primitives/email-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/views/compose-layout.test.tsx"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "apps/web/src/features/email-compose/views/compose-recipients.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(email): fix edge case

[#7017](https://github.com/macro-inc/macro/pull/7017), merged 2026-09-25.

## Symptom

A draft whose sending inbox was unavailable could block sending without leaving a usable sender picker.

## Root cause

The From selector fell back to the first link for display, and the compose layout could hide the picker when the selected address was absent.

## Fix

Show a Select sending inbox control while the ID is unresolved and surface the `no_link` error near the composer. Clear that error after the user explicitly chooses an available inbox.

## How it was found

_not recorded_

## Prevention

`email-compose/primitives/email-composer.test.ts` covers recovery from missing initial and draft senders. `email-compose/views/compose-layout.test.tsx` covers the unresolved picker and validation message.

## Prior art

- [#6939](https://github.com/macro-inc/macro/pull/6939): Changed the email inbox selector used by this flow.
