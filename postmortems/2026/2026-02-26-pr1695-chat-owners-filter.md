---
pr: 1695
title: "fix(soup): chat owners filter"
date: 2026-02-26
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/soup/examples/ai_tools_cli.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router/tests.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs"
severity: user-facing
source: enriched
---

# fix(soup): chat owners filter

[#1695](https://github.com/macro-inc/macro/pull/1695), merged 2026-02-26.

## Symptom

Filtering the unified list by chat owner returned HTTP 500.

## Root cause

The dynamic filters in `soup/src/outbound/pg_soup_repo/expanded/dynamic.rs` referenced `owner` for chat and project rows, where the ownership column is `userId`.

## Fix

Use the ownership column in `build_chat_filter` and `build_project_filter`. Owner filters can then run against the chat and project tables.

## How it was found

_not recorded_

## Prevention

`it_can_filter_chat_owners` in `soup/src/inbound/axum_router/tests.rs` checks API filter parsing. `test_all_filter_types_combined` in `soup/src/outbound/pg_soup_repo/expanded/tests.rs` exercises combined filters against the database.

## Prior art

None found.
