---
pr: 822
title: "fix(email): raise no new-email notification for Macro sign-in mail"
date: 2026-12-10
area: "email"
crates:
  - "email_core"
paths:
  - "crates/email/email/core/src/mailbox/inbox_sync/upsert_message/notifications.rs"
severity: internal
source: written
---

# fix(email): raise no new-email notification for Macro sign-in mail

[#822](https://github.com/macro-inc/macro-internal/pull/822).

## Symptom

No user saw it. A program or an account-manager key could read a person's Macro sign-in code from their notification list, push or event stream.

## Root cause

Inbox sync raised a new-email notification for Macro's sign-in emails like any other mail, and the notification carries the subject and snippet, which hold the code. Sign-in redaction covered only email and document-storage responses, not notification reads or their realtime fan-out.

## Fix

Inbox sync skips the new-email notification for mail from Macro's sign-in senders, as it already skipped Macro's own notification sender, so the code never enters a notification row, push or stream event.

## How it was found

Code reading during a security review of account managers (follow-up to #684).

## Prevention

Unit tests in the notifications module: every sign-in sender raises no notification; other senders still do.

## Prior art

#684 (account-manager keys count as programs; sign-in redaction for email and document-storage responses).
