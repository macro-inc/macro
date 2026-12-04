---
pr: 1143
title: "fix: handle ip context automatically for local environment"
date: 2026-01-23
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/macro_middleware/Cargo.toml"
  - "rust/cloud-storage/macro_middleware/src/tracking/mod.rs"
severity: user-facing
source: backfilled
---

# fix: handle ip context automatically for local environment

[#1143](https://github.com/macro-inc/macro/pull/1143), merged 2026-01-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Since we don't use the `local_auth` feature when running in docker by default we need a way to automatically handle making the IP context when running locally

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
