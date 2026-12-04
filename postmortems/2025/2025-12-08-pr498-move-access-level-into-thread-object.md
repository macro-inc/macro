---
pr: 498
title: "fix(email-service): Move access level into thread object"
date: 2025-12-08
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/email_service/src/api/email/threads/get.rs"
  - "rust/cloud-storage/models_email/Cargo.toml"
  - "rust/cloud-storage/models_email/src/email/service/thread.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Move access level into thread object

[#498](https://github.com/macro-inc/macro/pull/498), merged 2025-12-08.

## Symptom

Callers of the email thread endpoint received the access level outside the thread object, which made it harder to carry permissions with paginated threads.

## Root cause

The response type in `rust/cloud-storage/email_service/src/api/email/threads/get.rs` owned the access level. The shared `APIThread` model had no field for it.

## Fix

Add `access_level` to `APIThread` in `rust/cloud-storage/models_email/src/email/service/thread.rs`. Pass the computed level into `from_thread_with_messages` and return the populated thread in `GetThreadResponse`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
