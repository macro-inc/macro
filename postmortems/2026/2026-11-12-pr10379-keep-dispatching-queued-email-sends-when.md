---
pr: 10379
title: "fix(desktop): keep dispatching queued email sends when navigator.onLine reads offline"
date: 2026-11-12
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/email/email-send-dispatcher.test.ts"
  - "apps/web/src/lib/queries/email/email-send-dispatcher.ts"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(desktop): keep dispatching queued email sends when navigator.onLine reads offline

[#10379](https://github.com/macro-inc/macro/pull/10379), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The email send dispatcher returned early whenever `navigator.onLine` was false, which also stopped its poll loop. Native webviews can report offline while the API is reachable and may never fire `online`, so a queued send stayed on the device after the connection returned. This removes that gate: offline attempts fail quickly and back off through the journal's `nextAttemptAt` (capped at 30 s).

The GraphQL mutation queue is not the stuck part. The exploration run's queue summary shows the queued `SaveEmailDraft` was attempted a second time and the queue then emptied (depth 0). The item left on the device was the send journal's intent, which the dispatcher never attempted because `navigator.onLine` stayed false in the harness's loopback-only network.

Fixes https://github.com/macro-inc/macro/issues/10374

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/email-send-dispatcher.test.ts`

## Prior art

_not recorded_
