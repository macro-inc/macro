---
pr: 1374
title: "fix(ios) deliver all endpoints"
date: 2026-02-06
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/notification/Cargo.toml"
  - "rust/cloud-storage/notification/src/domain/service/egress.rs"
  - "rust/cloud-storage/notification/src/domain/service/test.rs"
severity: user-facing
source: backfilled
---

# fix(ios) deliver all endpoints

[#1374](https://github.com/macro-inc/macro/pull/1374), merged 2026-02-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

There was a bug which was short circuiting ios notification delivery if any of the endpoints were failing.

Now we attempt to deliver ALL device endpoints without short circuiting.

There is a unit test for this behaviour

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
