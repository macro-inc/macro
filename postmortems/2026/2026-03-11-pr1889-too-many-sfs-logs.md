---
pr: 1889
title: "fix(email): Too many sfs logs"
date: 2026-03-11
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/util/process_pre_insert/sfs_map.rs"
severity: user-facing
source: enriched
---

# fix(email): Too many sfs logs

[#1889](https://github.com/macro-inc/macro/pull/1889), merged 2026-03-11.

## Symptom

Email image caching produced excessive logs when fetching an image or storing it in the static file service failed.

## Root cause

In `sfs_map.rs`, the fetch and upload functions specified `err` in their tracing attributes, emitting errors for those operations.

## Fix

Remove `err` from the tracing instrumentation on the affected fetch and upload functions. Retain their spans and existing return types.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
