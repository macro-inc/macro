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
source: backfilled
---

# fix(email): address a reply to a mail you sent yourself back to you

[#13365](https://github.com/macro-inc/macro/pull/13365), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Replying to an email you sent only to yourself opened the reply with no recipients, and Send failed with "No recipients provided". A reply to your own message is addressed to the original's To recipients minus your own addresses, which left nobody. It now keeps the original's To when leaving you out would leave it empty, as other mail apps do. So a note to yourself is answered to you, and one sent To you with someone else on Cc replies To you and Cc them. Mail you sent to others still replies to only them. A message you sent with no To at all (Bcc only) is left as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/core/recipient-conversion.test.ts`

## Prior art

_not recorded_
