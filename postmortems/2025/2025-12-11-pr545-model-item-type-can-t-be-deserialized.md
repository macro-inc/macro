---
pr: 545
title: "fix (model): Item type can't be deserialized"
date: 2025-12-11
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/.gitignore"
  - "rust/cloud-storage/model/src/chat/mod.rs"
  - "rust/cloud-storage/model/src/document/mod.rs"
  - "rust/cloud-storage/model/src/item/mod.rs"
  - "rust/cloud-storage/model/src/item/tests.rs"
  - "rust/cloud-storage/model/src/project/mod.rs"
severity: user-facing
source: backfilled
---

# fix (model): Item type can't be deserialized

[#545](https://github.com/macro-inc/macro/pull/545), merged 2025-12-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

To get good oapi schemagen a custom serializer was written. The
serializer outputs types that match the generated schema, but
the deserializer was generated and doesn't match this type.

This pr updates the `Item` type to use generated `serde` and a hand-written
`ToSchema` implementation.

Testing showed that `skip_serializing_if="Option::is_none"` does not
work with `with="ts_seconds_option"`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/model/src/item/tests.rs`

## Prior art

_not recorded_
