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
source: enriched
---

# fix(email): say a queued send is waiting for a connection while offline

[#13059](https://github.com/macro-inc/macro/pull/13059), merged 2026-12-02.

## Symptom

An offline queued email kept showing Checking server acceptance even when no attempt reached the server.

## Root cause

`SendStatus` assumed any started submission was waiting for acceptance, and the dispatcher did not distinguish requests with no HTTP response.

## Fix

Record Waiting for a connection for a failed attempt with no response outside the dispatcher's timeout. Show that reason from the dispatch state in `queued-send-status.tsx`.

## How it was found

The PR body records the status-row regression reproducing the incorrect offline label.

## Prevention

`queued-send-status.test.tsx` and `email-send-dispatcher.test.ts` cover failed attempts that did not reach the server.

## Prior art

None found.
