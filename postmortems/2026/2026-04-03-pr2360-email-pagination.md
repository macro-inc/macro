---
pr: 2360
title: "fix(soup): Email pagination"
date: 2026-04-03
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/models_pagination/src/cursor.rs"
  - "rust/cloud-storage/models_soup/src/item.rs"
  - "rust/cloud-storage/soup/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix(soup): Email pagination

[#2360](https://github.com/macro-inc/macro/pull/2360), merged 2026-04-03.

## Symptom

Paging through email threads in Soup could repeat or skip results, or stop with threads
still available.

## Root cause

The cursor used per-sort thread timestamps while SQL used `effective_ts` as `sort_ts`.
The paginator also treated a short page as the final page, even when lateral filtering
removed threads after the SQL limit.

## Fix

`rust/cloud-storage/models_soup/src/item.rs` uses `sort_ts` in email cursors.
`models_pagination/src/cursor.rs` adds `ensure_cursor` and `soup/src/domain/service.rs`
uses it on pages containing email threads.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#368](https://github.com/macro-inc/macro/pull/368): Also corrects an ordering and limiting assumption in pagination.
