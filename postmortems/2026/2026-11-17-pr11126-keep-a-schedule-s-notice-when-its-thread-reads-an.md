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
source: backfilled
---

# fix(email): keep a schedule's notice when its thread reads an older draft

[#11126](https://github.com/macro-inc/macro/pull/11126), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

On a phone, the "Email scheduled" notice and its Undo can disappear a fraction of a second after Schedule send, replaced by the alert "Email scheduled for <time>. Cancel the schedule to edit." The alert is meant for a schedule made in another tab, not the one the user just made. On desktop the same alert stacks beside the notice.

After a schedule, the composer shows the message's thread, which mounts a new composer for the same draft. That composer can read the draft from before the schedule, because the thread's cached record is refreshed in the background. It starts unscheduled; its first fresh lifecycle read then finds the schedule, which it takes for one made elsewhere. A phone shows one notice at a time, so the alert replaces the notice and Undo goes with it.

The phone end-to-end test for this was kept as a known bug. Run 90 times with 8 workers against a built bundle, it lost the notice in 2 of 90 runs on main's code (3 of 90 in an earlier run) and in none of 90 on this branch, so it gates again.

## Fix

The composer that schedules records the schedule for the draft as soon as it commits. A composer mounted for that draft while the notice is open starts from that schedule instead of from its older read:

```
Schedule send ──► schedule commits ──► record {draft → send time} ──► show thread
                                                                        │
                                       new composer for the draft ◄─────┘
                                       reads an older draft (no send time)
                                       but starts from the recorded schedule
                                       ──► lifecycle read: scheduled, same time
                                       ──► no "scheduled elsewhere" alert
```

The record wins over the time the new composer read, so a reschedule seeds its new time over the old one; the read's delivery status is kept only when the read holds the same time. The record ends when the notice closes, when Undo or a cancel from either composer takes the schedule back, or 30 seconds after the notice shows, whichever comes first; the time limit covers a notice dismissed before it was ever shown, which never reports closing.

When a composer in this tab sees the schedule at another time (moved on another device), the record moves to that time: later composers start from where it went, and the notice keeps its Undo. A move seen while the thread is being marked done makes the composer that scheduled read the draft afresh; the notice gives the time that read finds, and shows only if it still finds a schedule.

If a composer in another view cancels or reschedules while the thread is being marked done, the record is gone by the time the notice would show: no notice announces a schedule that no longer exists, and the composer that scheduled reads the draft afresh instead of ignoring the change it saw meanwhile. After a cancel it stays open and editable.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts`
- `apps/web/src/features/email-compose/primitives/durable-send-composer.test.ts`
- `apps/web/src/features/email-compose/primitives/email-composer.test.ts`
- `apps/web/src/features/email-compose/primitives/schedule-recovery.test.ts`
- `apps/web/src/features/email-compose/primitives/send-schedule.test.ts`
- `apps/web/tests/email-e2e/states-send1-phone.spec.ts`

## Prior art

_not recorded_
