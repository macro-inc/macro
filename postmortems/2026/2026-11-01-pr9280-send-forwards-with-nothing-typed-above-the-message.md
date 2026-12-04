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
source: enriched
---

# fix(email-compose): send forwards with nothing typed above the message

[#9280](https://github.com/macro-inc/macro/pull/9280), merged 2026-11-01.

## Symptom

Forwarding without typing a note could fail for Gmail and Outlook with “Failed to send email.”

## Root cause

In `reply-composer.ts`, draft emptiness ignored forward recipients and the generated subject. The final save could drop the draft before the send queue needed its identity.

## Fix

Count To, Cc, and Bcc recipients as draft content for forwards. Keep reply emptiness checks independent of recipients inherited from the thread.

## How it was found

The durable send path failed with a missing draft identity, and the browser composer reproduced the failure.

## Prevention

Add no-note forward tests for both providers in `features/email-compose/primitives/reply-forward-kind.test.ts`.

## Prior art

None found.
