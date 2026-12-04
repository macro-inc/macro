---
pr: 3771
title: "fix(email): verify child email_links row before graph edge in /email/init"
date: 2026-06-04
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
  - "rust/cloud-storage/macro_db_client/src/in_progress_user_link.rs"
  - "rust/cloud-storage/macro_db_client/src/macro_user_links.rs"
  - "rust/cloud-storage/macro_db_client/src/macro_user_links/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): verify child email_links row before graph edge in /email/init

[#3771](https://github.com/macro-inc/macro/pull/3771), merged 2026-06-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The `/email/init` graph path inserted the delegation edge and deleted the in_progress row before checking whether the child had an `email_links` row, so a child who never connected their inbox got a 400 only after that state was already written, with no recovery path. Reorder so the child link is verified first (returning `400 "child has not connected their inbox yet"`), then write the edge + delete the in_progress row inside a single transaction.

Task: 019e938d-e7da-709e-b20e-3dc447c3b073

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
