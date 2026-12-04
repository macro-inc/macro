---
pr: 2564
title: "fix(soup): Soup ast does not support getting non task documents"
date: 2026-04-14
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs"
severity: user-facing
source: enriched
---

# fix(soup): Soup ast does not support getting non task documents

[#2564](https://github.com/macro-inc/macro/pull/2564), merged 2026-04-14.

## Symptom

A Soup filter for non-task documents omitted ordinary documents with no subtype.

## Root cause

`build_document_filter` in `rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs` generated a nullable subtype equality. Negating SQL unknown still produced unknown, so the rows were filtered out.

## Fix

The subtype predicate first checks that `dt.sub_type` is non-null. The negated task predicate can therefore include documents whose subtype is absent.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs` adds `test_dyn_filter_by_not_document_sub_type_task` to check that the filter excludes tasks and includes subtype-null rows.

## Prior art

None found.
