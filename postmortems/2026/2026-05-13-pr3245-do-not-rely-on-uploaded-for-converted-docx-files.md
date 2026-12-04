---
pr: 3245
title: "fix(finalizer): do not rely on uploaded for converted docx files"
date: 2026-05-13
area: "finalizer"
crates: []
paths:
  - "rust/cloud-storage/documents/src/domain/upload_finalize.rs"
severity: user-facing
source: enriched
---

# fix(finalizer): do not rely on uploaded for converted docx files

[#3245](https://github.com/macro-inc/macro/pull/3245), merged 2026-05-13.

## Symptom

_not recorded_

## Root cause

The converted document path in `documents/src/domain/upload_finalize.rs` did not use already persisted content before proceeding with upload finalization.

## Fix

Look up persisted content for the document ID first. Return it when available so converted documents can use their saved content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
