---
pr: 6205
title: "fix: constant time eq"
date: 2026-09-04
area: "repo"
crates:
  - "call"
  - "email_service"
  - "github"
  - "sync-service"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/call/Cargo.toml"
  - "crates/call/src/domain/service.rs"
  - "crates/github/Cargo.toml"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/api/calendar_watch.rs"
  - "services/sync-service/Cargo.toml"
  - "services/sync-service/src/auth.rs"
severity: user-facing
source: backfilled
---

# fix: constant time eq

[#6205](https://github.com/macro-inc/macro/pull/6205), merged 2026-09-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Use constant time eq for internal auth key header checks

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
