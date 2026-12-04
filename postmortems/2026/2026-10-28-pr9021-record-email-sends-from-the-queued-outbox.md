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
source: enriched
---

# fix(analytics): record email sends from the queued outbox

[#9021](https://github.com/macro-inc/macro/pull/9021), merged 2026-10-28.

## Symptom

Email send analytics stopped recording events after sends moved to the outbox.

## Root cause

The `email_message_sent` call lived in the old mutation that queued production sends bypassed.

## Fix

`send-queue.ts` records the event once when `sendEmailQueued` accepts a send. `send-telemetry.ts` sends the event with the reply indicator.

## How it was found

The PR body records that the event stopped firing after the outbox rollout.

## Prevention

`send-queue.test.ts` covers event emission for queued sends.

## Prior art

- [#8386](https://github.com/macro-inc/macro/pull/8386): Moved send paths to the queued outbox.
