---
pr: 11743
title: "fix(cache-core): keep the account witness when deleting records"
date: 2026-11-23
area: "cache-core"
crates:
  - "cache-core"
  - "client"
paths:
  - "crates/client/cache-core/src/engine.rs"
severity: user-facing
source: enriched
---

# fix(cache-core): keep the account witness when deleting records

[#11743](https://github.com/macro-inc/macro/pull/11743), merged 2026-11-23.

## Symptom

A reopened cache engine could retain records across an account transition when its account metadata was missing.

## Root cause

The cache engine's record deletion methods did not protect internal ownership metadata.

## Fix

`crates/client/cache-core/src/engine.rs` filters internal metadata out of both record deletion methods. Cache reset and clear still manage that metadata.

## How it was found

A local regression test showed different account-transition behavior for warm and reopened engines.

## Prevention

Both record deletion paths now preserve engine-owned metadata.

## Prior art

None found.
