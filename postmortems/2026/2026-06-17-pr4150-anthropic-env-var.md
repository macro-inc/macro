---
pr: 4150
title: "fix: anthropic env var"
date: 2026-06-17
area: "repo"
crates: []
paths:
  - ".github/workspace-dep-closures.json"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/anthropic/Cargo.toml"
  - "rust/cloud-storage/anthropic/src/config.rs"
severity: user-facing
source: enriched
---

# fix: anthropic env var

[#4150](https://github.com/macro-inc/macro/pull/4150), merged 2026-06-17.

## Symptom

_not recorded_

## Root cause

`anthropic/src/config.rs` read the provider credential directly through `std::env::var`.

## Fix

The provider configuration uses an `AnthropicApiKey` wrapper from `macro_env_var`. The crate and workspace dependency metadata include the new dependency.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
