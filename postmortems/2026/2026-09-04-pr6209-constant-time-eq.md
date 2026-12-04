---
pr: 6209
title: "fix constant time eq"
date: 2026-09-04
area: "unknown"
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
source: enriched
---

# fix constant time eq

[#6209](https://github.com/macro-inc/macro/pull/6209), merged 2026-09-04.

## Symptom

_not recorded_

## Root cause

The call service, calendar watch handler, and sync-service auth used ordinary equality for secret comparisons.

## Fix

Each of those paths now uses `subtle::ConstantTimeEq` for the supplied token or internal key comparison. The workspace provides the shared dependency.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6205](https://github.com/macro-inc/macro/pull/6205): Applied constant-time equality in an earlier comparison fix.
