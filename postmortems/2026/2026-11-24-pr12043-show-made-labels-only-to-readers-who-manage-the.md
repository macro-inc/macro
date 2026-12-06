---
pr: 12043
title: "fix(email): show made labels only to readers who manage the inbox"
date: 2026-11-24
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-49e0e176c6cf3e11ba7391b8ba1d28696a28c3e749825c2f87ca586459da015d.json"
  - ".sqlx/query-4fe1556d8ff81b45edd5b601b067f127844e51933d24c2c69d40339fee0dac08.json"
  - "crates/email/AGENTS.md"
  - "crates/email/fixtures/email_label_readers.sql"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/domain/service/followup.rs"
  - "crates/email/src/domain/service/previews.rs"
  - "crates/email/src/domain/service/send_attempt.rs"
  - "crates/email/src/domain/service/thread.rs"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/message.rs"
  - "crates/email/src/outbound/email_pg_repo/preview.rs"
  - "crates/email/src/outbound/email_pg_repo/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/test/folders.rs"
  - "crates/email/src/outbound/email_pg_repo/test/label_readers.rs"
  - "crates/email/src/outbound/email_pg_repo/test/labels.rs"
  - "crates/email/src/outbound/email_pg_repo/test/message.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_archive.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_unread.rs"
  - "crates/email/src/outbound/mailbox_pg/commands/test.rs"
severity: user-facing
source: enriched
---

# fix(email): show made labels only to readers who manage the inbox

[#12043](https://github.com/macro-inc/macro/pull/12043), merged 2026-11-24.

## Symptom

A thread viewer could see another inbox owner's custom Gmail labels or Outlook categories when opening shared mail.

## Root cause

`labels_by_thread_ids` and `labels_by_message_ids` selected labels by item ID without checking the reader's relationship to the inbox.

## Fix

The reads take the reader and return custom labels only for an owned or managed inbox. System labels still represent message state for all authorized readers.

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/email_pg_repo/test/label_readers.rs` covers custom-label visibility across reader roles.

## Prior art

None found.
