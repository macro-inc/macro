---
pr: 8610
title: "fix(email-compose): keep scheduled replies visible and stop duplicating quoted threads"
date: 2026-10-23
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
severity: user-facing
source: backfilled
---

# fix(email-compose): keep scheduled replies visible and stop duplicating quoted threads

[#8610](https://github.com/macro-inc/macro/pull/8610), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Two reply bugs, both older than the outbox work:

- **Scheduled replies vanished.** Scheduling a reply reset the composer and marked its draft discarded in the thread state, which hides it for the rest of the session. It only reappeared after a reload, which showed it with its "Scheduled for…" bar.
- **Quoted threads piled up.** Scheduling or sending a reply appends the quoted thread to the body, skipping it only when the editor already holds a quote node. A reloaded draft keeps that quote as plain blocks, because the server keeps the `macro_quote` class but strips the editor's `data-` markers. Every later schedule or send of that draft appended another copy.

## Fix

- `reply-composer.ts`: a successful schedule keeps the composer and its draft, as the new-email composer already does. The reply stays in the thread, locked, with "Scheduled for…" and Cancel.
- `reply-composer.ts`: delivery saves and sends skip appending the quoted thread when the composer has detected it in the saved body (`form.replyAppended()`).
- Tests: the schedule-ordering test now expects the reply to keep its confirmed schedule (it previously pinned the reset). A new test sends a reloaded reply and checks that the quote is not appended again; it fails without the fix.

Verified in the browser against dev: a scheduled reply stays visible with its bar, and rescheduling a reloaded reply keeps its quote count unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/send-schedule.test.ts`

## Prior art

_not recorded_
