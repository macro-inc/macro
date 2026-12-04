---
pr: 1733
title: "fix(comms): remove internal adapter"
date: 2026-03-02
area: "comms"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/ai_tools/src/tool_context.rs"
  - "rust/cloud-storage/comms/Cargo.toml"
  - "rust/cloud-storage/comms/src/outbound.rs"
  - "rust/cloud-storage/comms/src/outbound/http/user_repo.rs"
  - "rust/cloud-storage/comms_service/src/api/context.rs"
  - "rust/cloud-storage/comms_service/src/lib.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/context/test.rs"
  - "rust/cloud-storage/document_cognition_service/src/main.rs"
  - "rust/cloud-storage/document_storage_service/src/api/context.rs"
  - "rust/cloud-storage/document_storage_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(comms): remove internal adapter

[#1733](https://github.com/macro-inc/macro/pull/1733), merged 2026-03-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

removes the internal api endpoint adapter in favor of using a real db adapter

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
