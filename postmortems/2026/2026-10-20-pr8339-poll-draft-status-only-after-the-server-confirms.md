---
pr: 8339
title: "fix(email-compose): poll draft status only after the server confirms it"
date: 2026-10-20
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
severity: user-facing
source: backfilled
---

# fix(email-compose): poll draft status only after the server confirms it

[#8339](https://github.com/macro-inc/macro/pull/8339), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

While testing Outlook drafts in dev after #7461, email-service logged `message_operation_status_handler` "not found" errors: 12 across 7 draft IDs between 20:35 and 20:45 UTC. Each failing ID was a client-minted draft handle, polled about 25 ms after it was minted and before the save that creates the row had landed.

The standalone composer passed that handle to the message-operation query straight away. The query uses `retry: false`, and its refetch interval is off while it has no data. Its key also doesn't change when the same handle is later committed. So after the first 404, the composer stopped tracking that draft's provider status for good, including failures such as a rejected Outlook send. This affects Gmail too.

The thread reply card stuck on "Synchronizing draft…" was a different problem: a deploy setting. The dev pubsub worker that handled the session started with `OUTLOOK_WRITES_ENABLED` off, so the draft worker never picked up new drafts. Writes were turned on and the workers restarted at about 21:00. Nothing in this PR changes that.

## Fix

- `email-composer.ts`: the operation source now gets the draft ID only once `session.serverConfirmed()` is true. `reply-composer.ts` and this composer's other REST reads already do this.
- `draft-session-scenarios.test.ts`: new case, `reads operation status only under a server-confirmed draft ID`, for both the reply and compose surfaces. Before the fix, the compose case receives the queued client handle instead of `undefined` and fails.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts`

## Prior art

_not recorded_
