---
pr: 3512
title: "fix(soup): properties not applied to duplicate entities"
date: 2026-05-22
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo.rs"
severity: user-facing
source: enriched
---

# fix(soup): properties not applied to duplicate entities

[#3512](https://github.com/macro-inc/macro/pull/3512), merged 2026-05-22.

## Symptom

When a Soup item appeared in multiple groups, only its first row received entity properties.

## Root cause

`populate_properties` in `pg_soup_repo.rs` consumed each ID's map entry with `remove()`.

## Fix

Look up properties with `get()` and clone them when building each row. Repeated IDs now reuse the same fetched properties.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
