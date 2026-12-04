---
pr: 13752
title: "fix(email): retry a send at once when the page that claimed it is gone"
date: 2026-12-04
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-owner.ts"
  - "apps/web/src/lib/queries/email/email-send-dispatcher.test.ts"
  - "apps/web/src/lib/queries/email/email-send-dispatcher.ts"
  - "apps/web/src/lib/queries/email/email-send-journal.ts"
  - "apps/web/src/lib/queries/email/outbox-session.ts"
  - "apps/web/src/lib/queries/email/send-intent.ts"
  - "apps/web/src/lib/queries/email/send-telemetry.ts"
  - "docs/architecture/email.md"
  - "postmortems/2026/2026-12-04-pr13752-retry-a-send-at-once-when-the-page-that-claimed-it-is-gone.md"
severity: user-facing
source: written
---

# fix(email): retry a send at once when the page that claimed it is gone

[#13752](https://github.com/macro-inc/macro/pull/13752), merged 2026-12-04.

## Symptom

A reply sent just before a reload, or before closing and reopening the app,
showed as sent but reached the recipient a minute or more late: 66 s after one
cut-off request on dev, 123 s after two.

## Root cause

The dispatcher claims a send in the device's journal with a 60 s lease before
submitting it. A reload or close cancels the request in flight, and the server
may drop a disconnected request before recording the send. The dead page's
lease still stood, so the next page skipped the send until the lease expired.
The lease was the only liveness signal: a claim could not tell a live page from
a gone one. The GraphQL mutation queue had fixed the same gap (#11275), but the
email outbox keeps its own journal and never adopted that owner.

## Fix

The dispatcher claims under the mutation queue's page owner
(`mutation-queue-owner.ts`, now with name prefixes of its own): a live owner
whose Web Lock the page holds while shown and lets go on `pagehide`. Another
page waits for that lock; once granted, the claim counts as expired and the
send is retried through the existing status-first path. Admission is
serialized per attempt id, so a retry that races the dying request cannot send
twice. A hidden page hands its claims back unsent and claims nothing until
shown again, and a new or restored page waits up to 1 s for its lock before
claiming. Claims without a live
owner, and owners whose departure cannot be determined, keep their lease.

## How it was found

Reproduced on dev by cutting off the send request with a reload, and by holding
it and closing the tab, while timing the server's receipt against Send.

## Prevention

Dispatcher tests cover a page that is gone, hidden, or disposed on an account
switch (retried at once, status first); a live page, a claim without an owner
lock, and a failed departure check (the lease is waited out); and a claim made
before a hide (handed back unsent, then sent under the restored owner). Send
spans record `email_send.lease_takeover` and `email_send.live_owner`, so
takeovers and unprotected claims can be counted. `apps/web/AGENTS.md` now names
the email dispatcher under the shared owner rule.

## Prior art

- #11275: the same lease left behind by a reloaded page, in the GraphQL
  mutation queue; fixed with the page owner this change reuses rather than
  copies.
- #12132, #12203: graphql-cache coordinator liveness through Web Locks; a hung
  or failed `navigator.locks.query` means unknown, never gone, and lock names
  must be unique to their holder.
- #10379: queued sends must not gate on an unreliable browser flag
  (`navigator.onLine`); the lock check likewise only ever shortens a lease.
- #10253: a reply waits for the message it answers; the takeover keeps that
  ordering because it reuses the existing dispatch path.
