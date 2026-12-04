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
source: backfilled
---

# Fix(dss): thread commenter gets subscribed to thread

[#3173](https://github.com/macro-inc/macro/pull/3173), merged 2026-05-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

this pr fixes a bug where a non-owner and non-assignee commenter on a thread was not getting subscribed to the notificaitons for the thread

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
