---
pr: 5233
title: "fix(ci): fix non-deterministic test failure in import crate"
date: 2026-07-28
area: "ci"
crates:
  - "import"
paths:
  - "crates/import/src/domain/service.rs"
  - "crates/import/src/domain/service/test.rs"
severity: ci
source: enriched
---

# fix(ci): fix non-deterministic test failure in import crate

[#5233](https://github.com/macro-inc/macro/pull/5233), merged 2026-07-28.

## Symptom

The import crate's document property parsing test failed nondeterministically between builds.

## Root cause

The property order from `serde_json::Map` in `imported_notion_properties` depended on whether the ambient `preserve_order` feature was enabled.

## Fix

Sort imported properties by name in `crates/import/src/domain/service.rs`. Update the expected order in the document fetch parsing test.

## How it was found

A nondeterministic import test failure was observed in CI.

## Prevention

Update `notion_fetch_text_parses_the_fetch_document_shape` in `crates/import/src/domain/service/test.rs` to assert sorted output.

## Prior art

None found.
