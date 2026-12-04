---
pr: 13066
title: "fix(email): focus a phone draft's recipients after Retry"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/constants.ts"
  - "apps/web/src/features/email-compose/views/compose-recipients.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.test.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): focus a phone draft's recipients after Retry

[#13066](https://github.com/macro-inc/macro/pull/13066), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On a phone, a saved draft that already has recipients shows its To row as a summary button, so after a successful Retry the focus handoff from #12939 found no To input and focus fell to the page body. The handoff now falls back to that summary button, which takes focus without opening the recipient editor or raising the phone keyboard, and the summary's accessible name now starts with its field ("To: …") so a screen reader says where focus landed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/views/email-compose.test.tsx`

## Prior art

_not recorded_
