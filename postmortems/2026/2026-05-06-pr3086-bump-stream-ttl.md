---
pr: 3086
title: "fix(ai): bump stream ttl"
date: 2026-05-06
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/stream/src/domain/traits.rs"
severity: user-facing
source: enriched
---

# fix(ai): bump stream ttl

[#3086](https://github.com/macro-inc/macro/pull/3086), merged 2026-05-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Increase `DEFAULT_STREAM_TIMEOUT` in `stream/src/domain/traits.rs` from 300 to 1,800 seconds. The default stream timeout is now 30 minutes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
