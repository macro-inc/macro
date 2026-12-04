---
pr: 2967
title: "fix: custom deserialize NonEmpty"
date: 2026-04-30
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/github/Cargo.toml"
  - "rust/cloud-storage/non_empty/Cargo.toml"
  - "rust/cloud-storage/non_empty/src/lib.rs"
  - "rust/cloud-storage/non_empty/src/test.rs"
severity: user-facing
source: enriched
---

# fix: custom deserialize NonEmpty

[#2967](https://github.com/macro-inc/macro/pull/2967), merged 2026-04-30.

## Symptom

Deserializing an empty collection or string could construct a `NonEmpty` value.

## Root cause

`NonEmpty<T>` derived `Deserialize`, which populated the inner value without enforcing
the constructor's emptiness check.

## Fix

`rust/cloud-storage/non_empty/src/lib.rs` implements `Deserialize` by decoding `T` and
validating it via the `IsEmpty` bound. Empty values now return a deserialization error.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/non_empty/src/test.rs` adds rejection tests for empty vectors and
strings, successful deserialization tests for nonempty values, and a round-trip test.

## Prior art

None found.
