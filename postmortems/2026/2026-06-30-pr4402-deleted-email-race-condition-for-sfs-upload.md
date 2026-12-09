---
pr: 4402
title: "Fix deleted email race condition for sfs upload"
date: 2026-06-30
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-576221b6d3f191b995698d851ced4332fd14b911132220d622990149d33a533d.json"
  - "rust/cloud-storage/email_db_client/src/attachments/sfs/mod.rs"
severity: user-facing
source: enriched
---

# Fix deleted email race condition for sfs upload

[#4402](https://github.com/macro-inc/macro/pull/4402), merged 2026-06-30.

## Symptom

Saving the storage mapping for an email attachment could fail when the email was deleted during upload.

## Root cause

The insert in `email_db_client/src/attachments/sfs/mod.rs` always wrote the supplied attachment ID, even if the inbox sync delete had cascaded to its attachment row.

## Fix

Insert through a select that checks the attachment still exists when an ID is supplied. Keep insertion for a null attachment ID and skip the write if the referenced row is gone.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
