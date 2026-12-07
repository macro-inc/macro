---
pr: 13365
title: "fix(email): address a reply to a mail you sent yourself back to you"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/recipient-conversion.test.ts"
  - "apps/web/src/features/email-compose/core/recipient-conversion.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): address a reply to a mail you sent yourself back to you

[#13365](https://github.com/macro-inc/macro/pull/13365), merged 2026-12-03.

## Symptom

Replying to mail sent only to oneself opened with no recipients, and sending failed with No recipients provided.

## Root cause

`getReplyAllRecipients` removed the user's own addresses from the original To list even when doing so left it empty.

## Fix

In `recipient-conversion.ts`, keep the original To list for a self-only message when filtering would remove everyone. Preserve other recipients on Cc.

## How it was found

_not recorded_

## Prevention

`recipient-conversion.test.ts` covers self-only mail, self on To with another person on Cc, and a message also sent to someone else.

## Prior art

None found.
