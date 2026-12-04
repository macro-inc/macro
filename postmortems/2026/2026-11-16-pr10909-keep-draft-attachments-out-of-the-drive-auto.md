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
source: backfilled
---

# fix(email): keep draft attachments out of the Drive auto-import

[#10909](https://github.com/macro-inc/macro/pull/10909), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

New mail's document attachments are imported into Drive when their thread qualifies, and the rules didn't exclude drafts. A draft's message row is deleted when the draft is saved again under a new id, sent or discarded. `document_email` cascades with it, but the document stays, so it then lists in My Files as an ordinary file.

## Fix

- `email_db_client/src/attachments/provider/upload.rs`: `AND NOT m.is_draft` in both new-mail claim queries, their candidate pre-check and both backfill queries, as the Outlook attachment recheck already does. The sent message's own attachments are still imported when it arrives; opening a draft attachment still creates its document on demand; media uploads to static files are unchanged.
- The senderless-claim test from #10104 now uses a received message without a sender, since drafts no longer reach the document claims; its guarantee (every claimed row comes back) is unchanged.
- New fixture and tests: the new-mail import, the thread backfill and the mailbox backfill each leave a draft's attachment out and still import the reply in the same thread. All three fail without the change.
- `email_db_client/AGENTS.md` notes the rule.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
