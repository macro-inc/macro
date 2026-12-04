---
pr: 10104
title: "fix(email): stop Outlook projections waiting on dropped upload claims"
date: 2026-11-09
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
  - "models_email"
paths:
  - ".sqlx/query-38c8173d4560a732adab8015bfe9c20e9de0123a893a533dc128812a0c07ce25.json"
  - ".sqlx/query-8976f3104a963720af7dc9b2487d5c40c8f601d0ba6d5af3fb39d6537d3fd696.json"
  - ".sqlx/query-e44dde62eb784c276594bf82be1200455a3ac03ce1b515841dfe1d6e973683b9.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/projection.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/fixtures/upload_claim_tests.sql"
  - "crates/email_db_client/src/attachments/provider/upload.rs"
  - "crates/email_db_client/src/attachments/provider/upload/test.rs"
  - "crates/models_email/src/email/service/attachment.rs"
  - "services/email_service/src/outbound/mailbox_projection.rs"
  - "services/email_service/src/util/upload_attachment.rs"
  - "services/email_service/src/util/upload_attachment/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): stop Outlook projections waiting on dropped upload claims

[#10104](https://github.com/macro-inc/macro/pull/10104), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

The Outlook projection loop defers about 10.9k times a day with `defer_reason=effect`, and the rate is rising. The deferral logs no cause. Effect-deferred project spans had `outlook.attempts` up to 483 (median about 80), most of them sat at the 600 s backoff cap, and each took about 50 ms. So no upload ran at all: these were claims that never clear, not slow uploads.

The cause is in the claiming queries. `new_email_document_atts` and `new_email_media_atts` set `upload_claimed_at` in a CTE and then return the claimed rows through an inner join on `from_contact_id`. That column is nullable: an Outlook draft has no sender. For such a message the attachment is claimed but never returned, so it is never uploaded. The projection then finds the claim pending and returns `MailboxError::Effect`. Three minutes later the existing stale-claim reclaim releases it, and the next attempt claims and drops it again, without end.

## Fix

```
projection attempt
  reclaim claims older than 3 min           (existing)
  claim + return attachments
    before: INNER JOIN sender  -> sender-less rows claimed, not returned
    after:  LEFT JOIN sender   -> every claimed row is returned and uploaded
  any claim still pending?  -> Effect(AttachmentUploadPending { attachment_id, claim_age_seconds })
```

Messages stuck today recover on their next retry: the reclaim releases their stale claims, and the fixed query returns those attachments.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
