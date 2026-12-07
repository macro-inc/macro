---
pr: 958
title: "fix(email-service): Upsert thread history when upserting draft"
date: 2026-01-13
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/src/messages/insert.rs"
  - "rust/cloud-storage/email_db_client/src/user_history/mod.rs"
  - "rust/cloud-storage/email_service/src/api/email/drafts/create.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Upsert thread history when upserting draft

[#958](https://github.com/macro-inc/macro/pull/958), merged 2026-01-13.

## Symptom

Saving an email draft could leave its thread absent from user history.

## Root cause

`insert_draft` persisted the draft message but did not call `upsert_user_history` for
its thread. The history helper took a pool and could not use the draft transaction.

## Fix

`rust/cloud-storage/email_service/src/api/email/drafts/create.rs` upserts the thread's
history after inserting the draft message.
`rust/cloud-storage/email_db_client/src/user_history/mod.rs` accepts a PostgreSQL
executor so the history write uses the same transaction.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
