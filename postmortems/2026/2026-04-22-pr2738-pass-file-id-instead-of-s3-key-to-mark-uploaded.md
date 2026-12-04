---
pr: 2738
title: "fix(sfs): pass file_id instead of s3 key to mark_uploaded"
date: 2026-04-22
area: "sfs"
crates: []
paths:
  - "rust/cloud-storage/static_file_service/src/api/event/s3_create.rs"
severity: user-facing
source: enriched
---

# fix(sfs): pass file_id instead of s3 key to mark_uploaded

[#2738](https://github.com/macro-inc/macro/pull/2738), merged 2026-04-22.

## Symptom

The static-file service could fail to mark an S3 upload complete.

## Root cause

`handle_s3_create` passed the full S3 object key to `mark_uploaded`.

## Fix

Parse the key using `StaticFileKey::from_s3_key` in `s3_create.rs` and pass its `file_id` to the metadata client. Report parsing errors before attempting the metadata update.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
