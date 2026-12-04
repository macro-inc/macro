---
pr: 298
title: "fix(soup): project parent filter"
date: 2025-11-21
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs"
severity: user-facing
source: backfilled
---

# fix(soup): project parent filter

[#298](https://github.com/macro-inc/macro/pull/298), merged 2025-11-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

NB: This doesn't yet fix the behaviour for frecency priority sort, this behaviour would make that query much more complex. This will be done at a later time

Closes: https://linear.app/macro-eng/issue/M-5263/project-block-should-use-a-soup-query-with-filter-of-in-project-id-=


- **fix project parent filter**
- **fix tests**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs`

## Prior art

_not recorded_
