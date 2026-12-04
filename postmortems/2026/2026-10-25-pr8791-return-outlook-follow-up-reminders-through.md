---
pr: 8791
title: "fix(email): return Outlook follow-up reminders through mailbox commands"
date: 2026-10-25
area: "email"
crates:
  - "email"
  - "reminders"
paths:
  - "Cargo.lock"
  - "crates/email/AGENTS.md"
  - "crates/email/fixtures/email_outlook_threads.sql"
  - "crates/email/src/domain/service/followup.rs"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email/src/outbound/email_pg_repo/test/followup.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_archive.rs"
  - "crates/reminders/AGENTS.md"
  - "crates/reminders/Cargo.toml"
  - "crates/reminders/src/outbound/pg_reminders_repo/email_followup/test.rs"
  - "crates/reminders/src/outbound/pg_reminders_repo/email_followup/test/outlook.rs"
severity: user-facing
source: backfilled
---

# fix(email): return Outlook follow-up reminders through mailbox commands

[#8791](https://github.com/macro-inc/macro/pull/8791), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

"Remind me" failed with a 500 on every Outlook thread. Setting, undoing and returning a follow-up reminder all looked up the Gmail INBOX label row, which Outlook links never have, so each step ended in `LabelNotFound`. Reminders stuck in `returning` then made every reminder GET fail. Follow-up `unavailable` also read Gmail labels, so it missed Outlook trash and junk and treated a category named TRASH as the trash folder.

## Fix

Archive and follow-up reminders now share `set_thread_inbox`. For Outlook it queues `MailboxAction::Archived` through the existing mailbox command outbox, which records the pending mailbox state and thread visibility in one transaction. For Gmail it writes the INBOX label as before. The return still records `returned_at` before the inbox write, so sent-only threads become inbox-visible.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
