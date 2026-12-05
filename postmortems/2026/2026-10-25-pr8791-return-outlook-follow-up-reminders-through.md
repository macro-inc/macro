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
source: enriched
---

# fix(email): return Outlook follow-up reminders through mailbox commands

[#8791](https://github.com/macro-inc/macro/pull/8791), merged 2026-10-25.

## Symptom

Setting, undoing, or returning an Outlook follow-up reminder could fail with HTTP 500. A stuck return could also break reminder reads.

## Root cause

The follow-up code used Gmail system labels for inbox and unavailable state. Outlook mailboxes have no such label rows.

## Fix

Use `set_thread_inbox` for follow-up changes, using mailbox commands for Outlook and labels for Gmail. Read Outlook trash and junk state from mailbox facts.

## How it was found

_not recorded_

## Prevention

Add Postgres behavior coverage in `email_pg_repo/test/followup.rs` and `thread_archive.rs`, plus return and reconciliation cases in `reminders/src/outbound/pg_reminders_repo/email_followup/test/outlook.rs`.

## Prior art

None found.
