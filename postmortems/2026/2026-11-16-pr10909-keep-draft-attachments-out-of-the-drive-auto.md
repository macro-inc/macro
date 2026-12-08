---
pr: 10909
title: "fix(email): keep draft attachments out of the Drive auto-import"
date: 2026-11-16
area: "email"
crates:
  - "email_db_client"
paths:
  - ".sqlx/query-c734de6227e09a14dd701a5ba78398773a0bce377abbf6995ac879d5a16b6729.json"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/fixtures/draft_document_attachments.sql"
  - "crates/email_db_client/fixtures/upload_claim_tests.sql"
  - "crates/email_db_client/src/attachments/provider/upload.rs"
  - "crates/email_db_client/src/attachments/provider/upload/test.rs"
severity: user-facing
source: enriched
---

# fix(email): keep draft attachments out of the Drive auto-import

[#10909](https://github.com/macro-inc/macro/pull/10909), merged 2026-11-16.

## Symptom

A draft attachment could be imported into Drive and remain there as a standalone file after its draft was replaced or removed.

## Root cause

The new-mail and backfill claim queries accepted draft messages, whose deletion cascaded the email link while leaving the document.

## Fix

In `attachments/provider/upload.rs`, auto-import claim and candidate paths exclude draft rows. Eligible received mail attachments still reach Drive.

## How it was found

_not recorded_

## Prevention

`attachments/provider/upload/test.rs` and `fixtures/draft_document_attachments.sql` exercise new-mail, thread, and mailbox import.

## Prior art

- [#10104](https://github.com/macro-inc/macro/pull/10104): Fixed the claim-return behavior whose senderless fixture is updated here.
