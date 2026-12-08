---
pr: 2627
title: "fix(call): delete recording from s3"
date: 2026-04-16
area: "call"
crates: []
paths:
  - "rust/cloud-storage/call/.sqlx/query-b977844d337884ba073f0e79bdb5c07193441de40e9097a4d52140a48ddab8c4.json"
  - "rust/cloud-storage/call/src/domain/ports.rs"
  - "rust/cloud-storage/call/src/domain/service.rs"
  - "rust/cloud-storage/call/src/outbound/pg_call_repo.rs"
  - "rust/cloud-storage/call/src/outbound/s3_recording_storage.rs"
severity: user-facing
source: enriched
---

# fix(call): delete recording from s3

[#2627](https://github.com/macro-inc/macro/pull/2627), merged 2026-04-16.

## Symptom

Deleting a call record could leave its recording object in storage.

## Root cause

The repository deletion returned no recording key and the call service had no recording deletion operation to invoke.

## Fix

Return `recording_key` from the database delete in `pg_call_repo.rs`. Add deletion to the recording storage port and S3 adapter, and have the service attempt cleanup and log storage errors independently of the row deletion.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
