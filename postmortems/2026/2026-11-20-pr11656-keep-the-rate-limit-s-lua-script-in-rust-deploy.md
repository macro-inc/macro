---
pr: 11656
title: "fix(deploy): keep the rate limit's Lua script in Rust deploy builds"
date: 2026-11-20
area: "deploy"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(deploy): keep the rate limit's Lua script in Rust deploy builds

[#11656](https://github.com/macro-inc/macro/pull/11656), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Deploy builds of every service that depends on `rate_limit` have failed since #11620, because the nix source filter drops `crates/rate_limit/src/outbound/redis/token_bucket.lua`, which `rate_limit` embeds with `include_str!`. This adds `lua` to `assetFilter`, the same way `.sh`, `.mjs` and `.proto` were added for the files their crates embed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
