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
source: backfilled
---

# fix(soup): file assoc cursor

[#780](https://github.com/macro-inc/macro/pull/780), merged 2026-01-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes a recursion depth limit when deserializing large cursor values.

To prevent DOS attacks we set an upper size limit of 16kb for deserializing cursors with an unbounded recursion depth.

We also greatly reduce the json key sizes for cursors which is a non-breaking change because they are opaque to the client.

There are new errors to tell the client if the cursor is too big, and there is a unit test to assert the assoc:other filter cursor deserializes


- **fix filter deserialize with large values**
- **update tests**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/item_filters/src/ast/tests.rs`
- `rust/cloud-storage/item_filters/src/ast/tests/other.json`
- `rust/cloud-storage/soup/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_
