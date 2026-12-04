---
pr: 11770
title: "fix(cache-core): store records past the inflate bound raw"
date: 2026-11-23
area: "cache-core"
crates:
  - "cache-core"
  - "client"
paths:
  - "crates/client/cache-core/src/codec.rs"
severity: user-facing
source: enriched
---

# fix(cache-core): store records past the inflate bound raw

[#11770](https://github.com/macro-inc/macro/pull/11770), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

The cache record writer could compress an encoded record beyond the maximum size the reader would inflate.

## Fix

Limit compression in `cache-core`'s `codec.rs` to encoded sizes at or below `RECORD_MAX_INFLATED_BYTES`. Write larger records raw so the reader can still load them.

## How it was found

_not recorded_

## Prevention

The PR body records a test checking the exact bound and the raw round trip one byte above it.

## Prior art

None found.
