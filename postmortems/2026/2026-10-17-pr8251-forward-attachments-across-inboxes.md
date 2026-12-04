---
pr: 8251
title: "fix(email): forward attachments across inboxes"
date: 2026-10-17
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
paths:
  - ".sqlx/query-700065c1f792018d70813197362247a36e6379b82d71444aab73e5cd702d4b94.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain.rs"
  - "crates/email/src/domain/forwarded_attachments.rs"
  - "crates/email/src/domain/forwarded_attachments/test.rs"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/attachments/forwarded.rs"
  - "crates/email_db_client/src/attachments/forwarded/test.rs"
  - "docs/agent-guide/email.md"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api/context.rs"
  - "services/email_service/src/api/email/drafts/add_forwarded_attachment.rs"
  - "services/email_service/src/outbound.rs"
  - "services/email_service/src/outbound/forwarded_attachments.rs"
  - "services/email_service/src/outbound/scheduled_delivery.rs"
  - "services/email_service/src/pubsub/scheduled/context.rs"
  - "services/email_service/src/server.rs"
  - "services/email_service/src/util/gmail/send.rs"
  - "services/email_service/src/util/gmail/send/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): forward attachments across inboxes

[#8251](https://github.com/macro-inc/macro/pull/8251), merged 2026-10-17.

## Symptom

_not recorded_

## Root cause

Forwarding a received email and choosing another account in the composer’s From dropdown keeps the original attachment IDs while moving the draft to the sending inbox. Attachment registration looked for those IDs in the sending inbox, and delivery also used that inbox’s Gmail credentials, so an otherwise valid forward could not include its original files.

## Fix

The email domain authorizes the authenticated caller against both inboxes. Registration and delivery retain the original attachment’s inbox separately from the destination draft’s inbox. Delivery checks the persisted sending actor’s current access before downloading cross-inbox files, including after a scheduled delay.

```text
Received attachment in inbox A
    → caller can access A and sending inbox B
    → register original attachment on draft in B
    → recheck actor access at delivery
    → download with A’s credentials, send with B’s credentials
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
