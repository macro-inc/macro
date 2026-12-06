---
pr: 5694
title: "fix(email): scope sender Signal/Noise/Block to the thread's inbox"
date: 2026-08-17
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/EmailContext.tsx"
  - "apps/web/src/features/next-soup/actions/make-block-sender-action.ts"
  - "apps/web/src/features/next-soup/actions/make-sender-filter-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-sender-filter-action.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
severity: user-facing
source: enriched
---

# fix(email): scope sender Signal/Noise/Block to the thread's inbox

[#5694](https://github.com/macro-inc/macro/pull/5694), merged 2026-08-17.

## Symptom

Marking a sender Signal or Noise or blocking them from a secondary inbox could apply to the primary inbox instead.

## Root cause

Soup actions omitted `X-Email-Link-Id`, so the backend selected the primary inbox. `EmailContext.tsx` likewise omitted it for Signal and Noise actions.

## Fix

The Soup actions and thread provider pass the thread's inbox link into sender actions. `service-email/client.ts` forwards it on filter requests, `thread.ts` reuses it for undo, and the batch action deduplicates by inbox and sender.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/actions/make-sender-filter-action.test.ts` verifies inbox scoping and distinct filter operations for the same sender in two inboxes.

## Prior art

None found.
