---
pr: 370
title: "fix(email-service): Filter out drafts for shared threads"
date: 2025-12-01
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/threads/get.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Filter out drafts for shared threads

[#370](https://github.com/macro-inc/macro/pull/370), merged 2025-12-01.

## Symptom

A recipient opening a shared email thread could see the owner's drafts.

## Root cause

`get_thread_handler` in `email_service/src/api/email/threads/get.rs` included all fetched messages in the shared response.

## Fix

After resolving shared access, `get_thread_handler` retains messages where `is_draft` is false. The filtering runs in the shared access branch.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
