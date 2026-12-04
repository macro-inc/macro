---
pr: 325
title: "fix: missing cargo features"
date: 2025-11-24
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/email/Cargo.toml"
severity: user-facing
source: enriched
---

# fix: missing cargo features

[#325](https://github.com/macro-inc/macro/pull/325), merged 2025-11-24.

## Symptom

The `email` crate failed to compile because of a missing Cargo feature.

## Root cause

`email/Cargo.toml` omitted the `chrono` and `uuid` features of the `doppleganger` dependency.

## Fix

Enabled both features in `email/Cargo.toml`. This enables dependency support for both types.

## How it was found

A compilation error identified the missing feature.

## Prevention

No new regression test added.

## Prior art

None found.
