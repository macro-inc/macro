---
pr: 13059
title: "fix(email): say a queued send is waiting for a connection while offline"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/queued-send-status.test.tsx"
  - "apps/web/src/features/email-compose/queued-send-status.tsx"
  - "apps/web/src/lib/queries/email/email-send-dispatcher.test.ts"
  - "apps/web/src/lib/queries/email/email-send-dispatcher.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): say a queued send is waiting for a connection while offline

[#13059](https://github.com/macro-inc/macro/pull/13059), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-61: Offline: queued email send stays labelled "Checking server acceptance" in Drafts

## Fix

The status row showed "Checking server acceptance" for any send whose submission had started, even when every attempt failed without reaching the server. The send dispatcher now records "Waiting for a connection." when an attempt gets no HTTP response (other than its own timeout), and the row shows the dispatcher's reason once an attempt has failed.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-61/evidence/after-unit-tests.log`: all `src/lib/queries/email` and `src/features/email-compose` tests pass (1273), except `compose-persistence.test.ts` "announces where a schedule moved while the thread was marked done", which fails the same way on unchanged main because it depends on today's date
- **Checks:** `just check`, `bun run check`, `bunx vitest run src/lib/queries/email src/features/email-compose` (includes the existing test that retries after the API returns, which covers the earlier queued-send retry fix)

## Prior art

_not recorded_
