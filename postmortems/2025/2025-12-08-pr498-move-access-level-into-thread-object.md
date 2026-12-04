---
pr: 498
title: "fix(email-service): Move access level into thread object"
date: 2025-12-08
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/email_service/src/api/email/threads/get.rs"
  - "rust/cloud-storage/models_email/Cargo.toml"
  - "rust/cloud-storage/models_email/src/email/service/thread.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Move access level into thread object

[#498](https://github.com/macro-inc/macro/pull/498), merged 2025-12-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Instead of having it outside thread object, put it inside. Better for pagination and vibes

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
