---
pr: 11191
title: "fix(email-compose): keep an Outlook From choice made while the draft syncs"
date: 2026-11-18
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/draft-transfer.test.ts"
  - "apps/web/src/lib/queries/email/draft.ts"
  - "apps/web/tests/email-e2e/compose-new.spec.ts"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/ways-compose3-inbox.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): keep an Outlook From choice made while the draft syncs

[#11191](https://github.com/macro-inc/macro/pull/11191), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

In an Outlook inbox, choosing another inbox in a composer's From was sometimes dropped. From went back to the first inbox with "The inbox change did not complete…", and the email was sent from the inbox the composer started in.

Choosing From saves the draft and then asks the email service to move it to the other inbox. An Outlook draft's save is written to Outlook after the save request returns. The service refuses to move a draft while that write is running ("Wait for the draft's current operation…", HTTP 409). The composer treated the refusal as a failed move, so it cancelled the move and restored From.

The browser tests for this chose From only after waiting for Outlook to hold the draft. Even so, on main they failed in 6 of 32 runs, because choosing From saves the draft again. Choosing From while the write is still running is the ordinary case. With the tests changed to do that, main failed in 157 of 180 runs:
- new email: 75 of 90;
- reply: 82 of 90.

All of those failures were at the From check.

## Fix

```
choose From ─► save (Outlook write queued) ─► POST /drafts/{id}/transfer
before: 409 busy ─► recover(op) ─► move cancelled, From restored
after:  409 ─► GET /drafts/{id}/operation until it leaves PENDING (≤ 30 s)
              └─► SYNCHRONIZED ─► POST /transfer again, same operation id ─► moved
```

A refused move is not committed. The service treats a repeated operation id as the same move, so asking again cannot move the draft twice. Recovery, which cancels the operation, still runs only after the last refusal.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/draft-transfer.test.ts`
- `apps/web/tests/email-e2e/compose-new.spec.ts`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/ways-compose3-inbox.spec.ts`

## Prior art

_not recorded_
