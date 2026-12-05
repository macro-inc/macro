---
pr: 4172
title: "fix(comms): missing cargo feature"
date: 2026-06-17
area: "comms"
crates: []
paths:
  - "rust/cloud-storage/comms_db_client/Cargo.toml"
severity: user-facing
source: enriched
---

# fix(comms): missing cargo feature

[#4172](https://github.com/macro-inc/macro/pull/4172), merged 2026-06-17.

## Symptom

_not recorded_

## Root cause

The `channels` dependency in `rust/cloud-storage/comms_db_client/Cargo.toml` enabled only the outbound feature.

## Fix

Add the inbound feature alongside outbound. Both are now enabled with default features disabled.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
