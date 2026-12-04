---
pr: 1049
title: "fix: lower file association cardinality [TEMPORARY]"
date: 2026-01-16
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/item_filters/src/ast/document.rs"
  - "rust/cloud-storage/item_filters/src/ast/tests.rs"
  - "rust/cloud-storage/model/src/document/file_type/tests.rs"
  - "rust/cloud-storage/model_file_type/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix: lower file association cardinality [TEMPORARY]

[#1049](https://github.com/macro-inc/macro/pull/1049), merged 2026-01-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

brought cursor length from 16k to 2-3k because we were hitting the alb limit. the true fix is to not expand into file types in the cursor and use the association. that can come later though

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/item_filters/src/ast/tests.rs`
- `rust/cloud-storage/model/src/document/file_type/tests.rs`

## Prior art

_not recorded_
