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
source: enriched
---

# fix(email): stop the Scheduled banner flashing over a thread after a send

[#13286](https://github.com/macro-inc/macro/pull/13286), merged 2026-12-03.

## Symptom

An immediate email reply could briefly display a Scheduled banner and shift the thread when it left the local queue.

## Root cause

The pending-sends read could still carry an immediate send with the undo deadline as its time after the local queue entry departed.

## Fix

Number server reads and record the last read generation when a local send departs. `QueuedSendStatus` suppresses the stale row until a newer read arrives.

## How it was found

_not recorded_

## Prevention

Added stale row coverage in `queued-send-status.test.tsx` and `lib/queries/email/queued-sends.test.ts`.

## Prior art

None found.
