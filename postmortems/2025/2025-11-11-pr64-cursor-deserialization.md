---
pr: 64
title: "fix(soup): cursor deserialization"
date: 2025-11-11
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/models_pagination/src/axum.rs"
  - "rust/cloud-storage/models_pagination/src/cursor.rs"
  - "rust/cloud-storage/soup/Cargo.toml"
  - "rust/cloud-storage/soup/src/domain/models.rs"
  - "rust/cloud-storage/soup/src/domain/service.rs"
  - "rust/cloud-storage/soup/src/domain/service/tests.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router/tests.rs"
severity: user-facing
source: enriched
---

# fix(soup): cursor deserialization

[#64](https://github.com/macro-inc/macro/pull/64), merged 2025-11-11.

## Symptom

Soup could return a next-page cursor that its request handler could not deserialize.

## Root cause

The service used `paginate_on`, emitting a cursor without a filter. The Axum decoder
expected a filter value, and `CursorVal.filter` had no Serde default.

## Fix

The two pagination paths in `rust/cloud-storage/soup/src/domain/service.rs` now pass the
request filters to `paginate_filter_on`.
`rust/cloud-storage/models_pagination/src/cursor.rs` defaults missing filters, with a
matching `Default` bound in the Axum extractor, so older cursors can still be decoded.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/soup/src/domain/service/tests.rs` updates the frecency fallback,
pagination, and resume assertions to decode cursors carrying `EntityFilterAst`.
`rust/cloud-storage/soup/src/inbound/axum_router/tests.rs` adds router coverage with a
cursor fixture that omits the filter.

## Prior art

None found.
