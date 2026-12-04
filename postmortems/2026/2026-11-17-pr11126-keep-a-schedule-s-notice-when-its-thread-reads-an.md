---
pr: 11126
title: "fix(email): keep a schedule's notice when its thread reads an older draft"
date: 2026-11-17
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/durable-send-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/email-send-schedule.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/schedule-recovery.test.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/tests/email-e2e/states-send1-phone.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): keep a schedule's notice when its thread reads an older draft

[#11126](https://github.com/macro-inc/macro/pull/11126), merged 2026-11-17.

## Symptom

On phones, the Email scheduled notice and Undo could be replaced by an alert for a schedule made elsewhere. Desktop could show both notices.

## Root cause

The remounted composer could see the cached unscheduled draft, then mistake its first fresh schedule read for an external update.

## Fix

`email-send-schedule.ts` records the schedule alongside the local notice. A new composer for that draft starts with the same schedule while the notice is open, and the compose paths check that the schedule still exists before showing the notice.

## How it was found

Repeated phone end-to-end runs reproduced the notice loss intermittently.

## Prevention

`apps/web/tests/email-e2e/states-send1-phone.spec.ts` re-enables the regression, and `apps/web/src/features/email-compose/primitives/send-schedule.test.ts` covers scheduling state.

## Prior art

None found.
