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
source: backfilled
---

# fix(email-compose): flag Outlook subjects over 255 characters

[#8796](https://github.com/macro-inc/macro/pull/8796), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

Exchange keeps at most 255 characters of a message subject ([EWS Subject](https://learn.microsoft.com/en-us/exchange/client-developer/web-service-reference/subject), [Exchange Online limits](https://learn.microsoft.com/en-us/office365/servicedescriptions/exchange-online-service-Description/exchange-online-limits)). The composer accepted any length from an Outlook sender with no warning, so a long subject could not arrive as typed. Microsoft does not document whether Graph rejects or truncates a longer subject.

## Fix

The subject field reads the sending inbox's provider. For Outlook, a subject over 255 characters marks the field invalid and shows a hint under it with the length. The text is never shortened. Gmail has no limit, so Gmail senders see no change.

```
From inbox ──provider──▶ subjectLimitChars ──255 or none──▶ subjectLimitHint ──▶ hint + aria-invalid
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/views/compose-subject.test.tsx`
- `apps/web/src/features/email-compose/views/reply-envelope.test.tsx`

## Prior art

_not recorded_
