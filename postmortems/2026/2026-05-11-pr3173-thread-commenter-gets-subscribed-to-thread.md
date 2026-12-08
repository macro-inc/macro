---
pr: 3173
title: "Fix(dss): thread commenter gets subscribed to thread"
date: 2026-05-11
area: "dss"
crates: []
paths:
  - "rust/cloud-storage/document_storage_service/src/api/annotations/create_comment.rs"
  - "rust/cloud-storage/document_storage_service/src/api/annotations/mod.rs"
  - "rust/cloud-storage/document_storage_service/src/api/annotations/test.rs"
severity: user-facing
source: enriched
---

# Fix(dss): thread commenter gets subscribed to thread

[#3173](https://github.com/macro-inc/macro/pull/3173), merged 2026-05-11.

## Symptom

A prior commenter who neither owned the document nor was assigned to the task could miss later thread replies.

## Root cause

`create_comment_handler` derived thread participants from each comment's owner, even when the sender field identified the actual commenter.

## Fix

`create_comment.rs` passes sender IDs to `compute_notification_recipients`, falling back to the owner for legacy comments. This includes the actual commenters in the thread reply audience.

## How it was found

_not recorded_

## Prevention

`non_owner_non_assignee_commenter_gets_subsequent_thread_reply` in `rust/cloud-storage/document_storage_service/src/api/annotations/test.rs` covers the prior commenter case.

## Prior art

None found.
