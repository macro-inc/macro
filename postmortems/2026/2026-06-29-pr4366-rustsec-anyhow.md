---
pr: 4366
title: "fix rustsec anyhow"
date: 2026-06-29
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
severity: user-facing
source: enriched
---

# fix rustsec anyhow

[#4366](https://github.com/macro-inc/macro/pull/4366), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`rust/cloud-storage/Cargo.lock` changes the locked `anyhow` version from 1.0.102 to 1.0.103. It updates the corresponding checksum.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
