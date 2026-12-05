---
pr: 1270
title: "fix(email-service): Inbox thread filtering"
date: 2026-02-02
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/src/threads/update.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Inbox thread filtering

[#1270](https://github.com/macro-inc/macro/pull/1270), merged 2026-02-02.

## Symptom

A thread could appear in the inbox when every message carrying the inbox label was sent mail.

## Root cause

`update_thread_metadata` in `email_db_client/src/threads/update.rs` accepted any `INBOX` label without checking for `SENT` on that message.

## Fix

The visibility predicate requires `INBOX` without `SENT` on the same message. Drafts created in the app still qualify.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
