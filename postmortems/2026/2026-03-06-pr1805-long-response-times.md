---
pr: 1805
title: "fix: long response times"
date: 2026-03-06
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/Cargo.toml"
  - "rust/cloud-storage/macro_auth/src/middleware/decode_jwt.rs"
  - "rust/cloud-storage/macro_tower_layers/Cargo.toml"
  - "rust/cloud-storage/macro_tower_layers/src/lib.rs"
  - "rust/cloud-storage/macro_tower_layers/src/test.rs"
  - "rust/cloud-storage/notification_service/Cargo.toml"
  - "rust/cloud-storage/notification_service/src/api/mod.rs"
severity: user-facing
source: backfilled
---

# fix: long response times

[#1805](https://github.com/macro-inc/macro/pull/1805), merged 2026-03-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR adds
  * Tokio task starvation logging via initializing the macro tower tracing layer
  * Address potential starvation 1: Switches the reqwest DNS resolution to hickory which does not synchronously block on syscalls
  * Address potential starvation 2: expensive key contruction on every successive jwt validation
  * Add tests for thread starvation logging
  * Add tests for long response logging (once the task is spawned)  

- **use async dns resolution**
- **avoid constant key re-init**
- **add thread starvation detection**
- **add tests for trace layer warn**
- **add test for starvation warning**

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
