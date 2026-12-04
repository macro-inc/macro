---
pr: 9021
title: "fix(analytics): record email sends from the queued outbox"
date: 2026-10-28
area: "analytics"
crates:
  - "web"
paths:
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/lib/queries/email/send-queue.test.ts"
  - "apps/web/src/lib/queries/email/send-queue.ts"
  - "apps/web/src/lib/queries/email/send-telemetry.ts"
severity: user-facing
source: backfilled
---

# fix(analytics): record email sends from the queued outbox

[#9021](https://github.com/macro-inc/macro/pull/9021), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

`email_message_sent` hasn't fired since Oct 23. #8386 made every send go through the queued outbox, and the only `track` call lived in the old send mutation, which production no longer uses. So email sends drop out of engaged users, the Email area and send rates.

## Fix

- Count each send once where the outbox accepts it (`sendEmailQueued`). Compose, reply, universal input and any future surface go through there.
- The event carries one flag, `isReply`. No content, subjects or addresses.
- It fires when a send is accepted, not when it's delivered. Undo doesn't retract it, which matches the old behaviour. Send Later is not counted, as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/send-queue.test.ts`

## Prior art

_not recorded_
