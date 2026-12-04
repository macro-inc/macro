---
pr: 13286
title: "fix(email): stop the Scheduled banner flashing over a thread after a send"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/queued-send-status.test.tsx"
  - "apps/web/src/features/email-compose/queued-send-status.tsx"
  - "apps/web/src/lib/queries/email/departed-sends.ts"
  - "apps/web/src/lib/queries/email/queued-sends.test.ts"
  - "apps/web/src/lib/queries/email/queued-sends.ts"
  - "apps/web/src/lib/queries/email/server-sends.ts"
severity: user-facing
source: backfilled
---

# fix(email): stop the Scheduled banner flashing over a thread after a send

[#13286](https://github.com/macro-inc/macro/pull/13286), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Every immediate send is accepted with its undo deadline as its send time, so a pending-sends read taken during the undo window lists a reply as scheduled. When this device then retired the reply, the queued-sends panel above the thread showed that row as "Scheduled · Cancel and restore" until the reread answered, about a second, pushing the thread down 69 px (129 px on a phone) and back. The server-sends module now numbers each read as it starts and publishes that number with its list, and the queued-sends module records each send that leaves this device's queue with the latest read number at that moment; every panel holds back that send's row until it shows a list from a later read, so a reread that fails, is skipped offline, or an older poll that lands late keeps the row hidden, and so does a panel that remounts or opens while the reread is out.

| Before | After |
| --- | --- |
|  |  |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/queued-send-status.test.tsx`
- `apps/web/src/lib/queries/email/queued-sends.test.ts`

## Prior art

_not recorded_
