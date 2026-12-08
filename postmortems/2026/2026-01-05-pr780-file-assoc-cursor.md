---
pr: 780
title: "fix(soup): file assoc cursor"
date: 2026-01-05
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/filter_ast/src/lib.rs"
  - "rust/cloud-storage/item_filters/src/ast.rs"
  - "rust/cloud-storage/item_filters/src/ast/document.rs"
  - "rust/cloud-storage/item_filters/src/ast/tests.rs"
  - "rust/cloud-storage/item_filters/src/ast/tests/other.json"
  - "rust/cloud-storage/models_pagination/Cargo.toml"
  - "rust/cloud-storage/models_pagination/src/axum.rs"
  - "rust/cloud-storage/models_pagination/src/cursor.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router/tests.rs"
severity: user-facing
source: enriched
---

# fix(soup): file assoc cursor

[#780](https://github.com/macro-inc/macro/pull/780), merged 2026-01-05.

## Symptom

A large file-association filter cursor could fail to deserialize at the JSON recursion limit.

## Root cause

The pagination extractor in `rust/cloud-storage/models_pagination/src/axum.rs` relied on the default JSON recursion limit when decoding nested filter expressions.

## Fix

`CursorExtractor` applies an input size limit and uses a cursor-specific JSON deserializer that accepts deeper filter expressions. The filter AST uses shorter serialized keys to reduce cursor size.

## How it was found

_not recorded_

## Prevention

The extractor in `models_pagination/src/axum.rs` rejects oversized cursors. `item_filters/src/ast/tests.rs` updates the serialized filter expectations, and the PR body records unit coverage for deserializing an `assoc:other` filter cursor.

## Prior art

- [#64](https://github.com/macro-inc/macro/pull/64): Earlier fix to Soup cursor deserialization in the same pagination code.
