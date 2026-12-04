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
source: backfilled
---

# fix(cache-core): store records past the inflate bound raw

[#11770](https://github.com/macro-inc/macro/pull/11770), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

A record whose encoded size is over 64 MiB could be stored deflated, but the reader refuses to inflate a blob past 64 MiB (`RECORD_MAX_INFLATED_BYTES`) and treats it as corrupt, which marks the whole cache for a reset. A record that size has not been seen; the writer should not be able to store what the reader rejects.

## Fix

- `cache-core`, `codec.rs`: a record is deflated only when its encoded size is at least `RECORD_COMPRESSION_MIN_BYTES` and at most `RECORD_MAX_INFLATED_BYTES`, the most the reader inflates. A larger one is stored raw, which the reader accepts. Builds before this one read it too, since they take a raw blob at any length.
- A test stores a record one byte past the bound and checks it is raw and reads back, and one exactly at the bound and checks it is deflated. On the parent commit it fails.

Stacked on #11769.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
