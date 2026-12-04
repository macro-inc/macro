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
source: backfilled
---

# Fix deleted email race condition for sfs upload

[#4402](https://github.com/macro-inc/macro/pull/4402), merged 2026-06-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fix race condition that happens when email gets deleted during sfs upload process

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
