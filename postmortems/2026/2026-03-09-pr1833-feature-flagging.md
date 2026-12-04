---
pr: 1833
title: "fix: feature flagging"
date: 2026-03-09
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/Cargo.toml"
  - "rust/cloud-storage/document_storage_service/Cargo.toml"
  - "rust/cloud-storage/frecency/Cargo.toml"
severity: user-facing
source: enriched
---

# fix: feature flagging

[#1833](https://github.com/macro-inc/macro/pull/1833), merged 2026-03-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The `authentication_service` manifest enables the `inbound` feature on a dependency. The `document_storage_service` and `frecency` manifests also update their dependency declarations.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
