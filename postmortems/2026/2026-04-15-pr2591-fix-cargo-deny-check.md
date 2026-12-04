---
pr: 2591
title: "fix(ci): fix cargo-deny check"
date: 2026-04-15
area: "ci"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/deny.toml"
severity: ci
source: backfilled
---

# fix(ci): fix cargo-deny check

[#2591](https://github.com/macro-inc/macro/pull/2591), merged 2026-04-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

1. Cargo.lock: rustls-webpki 0.103.10 → 0.103.12 (patches the vulnerability directly)
  2. deny.toml: Advisory ignores for RUSTSEC-2026-0098 and RUSTSEC-2026-0099 on rustls-webpki 0.101.7 (pinned by AWS SDK's rustls 0.21.x, no patch available in
  that line)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
