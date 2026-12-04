---
pr: 4127
title: "fix(ai): stop per-entity collapse in ContentSearch/NameSearch"
date: 2026-06-16
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/search/search_service/content.rs"
  - "rust/cloud-storage/ai_tools/src/search/search_service/name.rs"
severity: user-facing
source: enriched
---

# fix(ai): stop per-entity collapse in ContentSearch/NameSearch

[#4127](https://github.com/macro-inc/macro/pull/4127), merged 2026-06-16.

## Symptom

AI search returned only one matching message per channel or email thread.

## Root cause

`ContentSearch` and `NameSearch` requested collapse on `entity_id`, which represents the whole channel or thread for these results.

## Fix

`search_service/content.rs` and `name.rs` set `collapse` to `None`. Matching messages can now appear independently in the results.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
