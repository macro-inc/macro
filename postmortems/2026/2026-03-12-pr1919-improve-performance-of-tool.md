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
source: enriched
---

# fix(email-reverse-sfs): Improve performance of tool

[#1919](https://github.com/macro-inc/macro/pull/1919), merged 2026-03-12.

## Symptom

The reverse-SFS email tool was slow when processing large groups of linked accounts.

## Root cause

`fetch_messages_batch` in `process.rs` paged HTML-bearing messages with SQL `OFFSET` and `LIMIT` across the selected accounts.

## Fix

`reverse_sfs_mappings.rs` processes supplied link IDs independently and uses the resume offset for the ID list. `process.rs` replaces the old offset-based fetch and debug count with a message count for the selected scope.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
