---
pr: 6941
title: "fix(email): make scheduled send undo, cancel, and send paths consistent"
date: 2026-09-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/email-send-schedule.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/src/features/email-compose/tests/reply.ts"
severity: user-facing
source: backfilled
---

# fix(email): make scheduled send undo, cancel, and send paths consistent

[#6941](https://github.com/macro-inc/macro/pull/6941), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts`
- `apps/web/src/features/email-compose/primitives/send-schedule.test.ts`
- `apps/web/src/features/email-compose/tests/reply.ts`

## Prior art

_not recorded_
