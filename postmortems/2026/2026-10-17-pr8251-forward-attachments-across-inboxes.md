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
source: enriched
---

# fix(email): forward attachments across inboxes

[#8251](https://github.com/macro-inc/macro/pull/8251), merged 2026-10-17.

## Symptom

Forwarding an email from another sending inbox could omit the original attachments.

## Root cause

Attachment registration looked up source IDs in the destination inbox, and delivery used the destination inbox's credentials to fetch them.

## Fix

`forwarded_attachments.rs` authorizes the original inbox separately from the sending inbox. Delivery uses the source inbox for retrieval and rechecks the saved sending actor's current access.

## How it was found

_not recorded_

## Prevention

`crates/email/src/domain/forwarded_attachments/test.rs`, `crates/email_db_client/src/attachments/forwarded/test.rs`, and `services/email_service/src/util/gmail/send/test.rs` cover source inbox authorization and forwarding.

## Prior art

None found.
