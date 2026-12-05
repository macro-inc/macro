---
pr: 3838
title: "fix(environment): add aliases to environment for config loading"
date: 2026-06-08
area: "environment"
crates: []
paths:
  - "rust/cloud-storage/macro_env/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(environment): add aliases to environment for config loading

[#3838](https://github.com/macro-inc/macro/pull/3838), merged 2026-06-08.

## Symptom

Configuration loading failed when environment names came from the secret sync or local setup in their existing forms.

## Root cause

The environment enum in `macro_env/src/lib.rs` lacked Serde aliases for those spellings.

## Fix

The enum accepts additional production, development, and local spellings via Serde aliases. Existing configuration sources can deserialize to the same environment variants.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
