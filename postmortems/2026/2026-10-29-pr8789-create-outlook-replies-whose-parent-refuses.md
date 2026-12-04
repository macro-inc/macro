---
pr: 8789
title: "fix(email): create Outlook replies whose parent refuses createReply"
date: 2026-10-29
area: "email"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/drafts.rs"
  - "crates/email_api_client/src/outbound/outlook/drafts/test.rs"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
severity: user-facing
source: backfilled
---

# fix(email): create Outlook replies whose parent refuses createReply

[#8789](https://github.com/macro-inc/macro/pull/8789), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Some Outlook replies end up as INVALID_CONTENT and can never be saved or sent. Microsoft Graph refuses `createReply` for some same-mailbox parents with 400 `ErrorInvalidOperation`. Dev logs show six such refusals for one parent within an hour. The Outlook adapter mapped that refusal to a permanent error, and the draft worker then marked the draft invalid.

## Fix

```
create_draft(reply_to = parent)
  POST /me/messages/{parent}/createReply
    2xx                            -> use the native reply draft
    400 + ErrorInvalidOperation    -> warn with graph_request_id
                                      POST /me/messages with the same body
    429, 5xx, 401, 403, other 4xx  -> surface the error as before
```

The standalone draft carries the same correlation property, revision and RFC reply headers (In-Reply-To and References) that cross-mailbox replies already send. Creation recovery and recipient-side threading keep working.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
