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
source: enriched
---

# fix (model): Item type can't be deserialized

[#545](https://github.com/macro-inc/macro/pull/545), merged 2025-12-11.

## Symptom

A serialized cloud-storage `Item` could fail to deserialize.

## Root cause

In `rust/cloud-storage/model/src/item/mod.rs`, the custom serializer emitted a `type` tag while derived deserialization treated the sum type as untagged. Optional timestamps also used a skip attribute with `ts_seconds_option`.

## Fix

Derive both Serde traits for `Item` with a snake-case `type` tag and implement `ToSchema` explicitly to keep the OpenAPI references. Remove the skip attributes from the affected optional timestamp fields.

## How it was found

Testing exposed the incompatibility between `skip_serializing_if` and `ts_seconds_option`.

## Prevention

Add tests in `rust/cloud-storage/model/src/item/tests.rs` for schema equivalence and the discriminator’s variant references.

## Prior art

None found.
