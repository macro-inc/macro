---
pr: 1013
title: "fix(sfs): Don't validate owner_id for internal requests"
date: 2026-01-15
area: "sfs"
crates: []
paths:
  - "rust/cloud-storage/static_file_service/src/api/file/delete_file.rs"
severity: user-facing
source: enriched
---

# fix(sfs): Don't validate owner_id for internal requests

[#1013](https://github.com/macro-inc/macro/pull/1013), merged 2026-01-15.

## Symptom

Internal file deletion requests failed the owner check when the caller and file owner
IDs differed.

## Root cause

`handle_delete_file` applied the owner comparison to every request.

## Fix

`rust/cloud-storage/static_file_service/src/api/file/delete_file.rs` takes an optional
validated internal key. The owner check now runs only when that validated key is absent.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
