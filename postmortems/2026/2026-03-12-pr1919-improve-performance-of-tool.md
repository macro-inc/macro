---
pr: 1919
title: "fix(email-reverse-sfs): Improve performance of tool"
date: 2026-03-12
area: "email-reverse-sfs"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/bin/reverse_sfs_mappings/process.rs"
  - "rust/cloud-storage/email_service/src/bin/reverse_sfs_mappings/reverse_sfs_mappings.rs"
severity: user-facing
source: backfilled
---

# fix(email-reverse-sfs): Improve performance of tool

[#1919](https://github.com/macro-inc/macro/pull/1919), merged 2026-03-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Donkey did it in a silly way. Updating it to be much more performant for larger link_id groupings.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
