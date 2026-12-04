---
pr: 11656
title: "fix(deploy): keep the rate limit's Lua script in Rust deploy builds"
date: 2026-11-20
area: "deploy"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(deploy): keep the rate limit's Lua script in Rust deploy builds

[#11656](https://github.com/macro-inc/macro/pull/11656), merged 2026-11-20.

## Symptom

Rust deployment builds for services depending on `rate_limit` failed because an embedded source asset was missing.

## Root cause

The Nix `assetFilter` excluded `token_bucket.lua`, which the crate reads using `include_str!`.

## Fix

`nix/cloud-storage.nix` adds `lua` to the source asset filter. The embedded token bucket script is now available when those services compile.

## How it was found

Deployment builds failed after the rate-limit crate was introduced.

## Prevention

No new regression test added.

## Prior art

- [#11620](https://github.com/macro-inc/macro/pull/11620): Introduced the dependency on the embedded Lua script.
