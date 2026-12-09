---
pr: 12917
title: "fix(email): restore a Gmail thread from Trash to the inbox"
date: 2026-12-01
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "gmail_emulator"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email/src/outbound/email_pg_repo/test/folders.rs"
  - "crates/email_db_client/AGENTS.md"
  - "crates/gmail_emulator/AGENTS.md"
  - "crates/gmail_emulator/src/mailbox.rs"
  - "crates/gmail_emulator/src/test/mail.rs"
severity: user-facing
source: enriched
---

# fix(email): restore a Gmail thread from Trash to the inbox

[#12917](https://github.com/macro-inc/macro/pull/12917), merged 2026-12-01.

## Symptom

Restoring a received Gmail thread from Trash could leave it archived instead of back in the inbox.

## Root cause

Gmail removes INBOX when adding TRASH, but restore only removed TRASH. The local copy could temporarily retain INBOX and cause an immediate restore to skip that write.

## Fix

In `set_gmail_thread_trash`, add INBOX before removing TRASH for received mail and remove INBOX after trashing. Match this provider behavior in the emulator.

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/email_pg_repo/test/folders.rs` and `crates/gmail_emulator/src/test/mail.rs` cover label transitions.

## Prior art

None found.
