---
pr: 9280
title: "fix(email-compose): send forwards with nothing typed above the message"
date: 2026-11-01
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-forward-kind.test.ts"
severity: user-facing
source: backfilled
---

# fix(email-compose): send forwards with nothing typed above the message

[#9280](https://github.com/macro-inc/macro/pull/9280), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

Forwarding an email without typing a note above the forwarded message failed with "Failed to send email", for Gmail and Outlook inboxes alike. Both providers send such forwards.

A forward with no typed text, no attachments and its auto-filled `Fwd:` subject counted as an empty draft. The save before sending dropped the draft, so the send queue had nothing to deliver ("Draft identity is required to queue a send").

MACRO-4500

## Fix

- `reply-composer.ts`: a forward's recipients now count as draft content, as a new email's do. A forward's recipients are typed in; replies keep ignoring the recipients they take from the thread.
- `reply-forward-kind.test.ts`: sends a Gmail and an Outlook forward with nothing typed through the durable send path and checks the send carries its draft.

Proof: the test fails without the fix, and a real-browser run of the reply composer shows "Failed to send email" before the fix and the forward queued, forwarded message included, after it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/reply-forward-kind.test.ts`

## Prior art

_not recorded_
