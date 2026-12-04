---
pr: 2323
title: "fix(search): drop document name covering index and create the index without name"
date: 2026-03-31
area: "search"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/migrations/20260331180000_document_name_search_covering_index.sql"
severity: user-facing
source: backfilled
---

# fix(search): drop document name covering index and create the index without name

[#2323](https://github.com/macro-inc/macro/pull/2323), merged 2026-03-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

we were running into size limits, this still gives us some benefits. manually removed migration from dev

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
