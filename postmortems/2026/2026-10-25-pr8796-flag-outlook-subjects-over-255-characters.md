---
pr: 8796
title: "fix(email-compose): flag Outlook subjects over 255 characters"
date: 2026-10-25
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/constants.ts"
  - "apps/web/src/features/email-compose/core/email-sender.ts"
  - "apps/web/src/features/email-compose/core/subject-limit.ts"
  - "apps/web/src/features/email-compose/views/compose-subject.test.tsx"
  - "apps/web/src/features/email-compose/views/compose-subject.tsx"
  - "apps/web/src/features/email-compose/views/reply-envelope.test.tsx"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): flag Outlook subjects over 255 characters

[#8796](https://github.com/macro-inc/macro/pull/8796), merged 2026-10-25.

## Symptom

An Outlook sender could enter a subject over 255 characters without a warning.

## Root cause

The email subject controls did not use the sending inbox's provider to validate the subject length.

## Fix

`subject-limit.ts` derives a warning from the Outlook limit and the current subject. `compose-subject.tsx` and `reply-envelope.tsx` show accessible validation feedback while leaving the typed subject intact.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/views/compose-subject.test.tsx` and `apps/web/src/features/email-compose/views/reply-envelope.test.tsx` cover provider-specific subject hints.

## Prior art

None found.
