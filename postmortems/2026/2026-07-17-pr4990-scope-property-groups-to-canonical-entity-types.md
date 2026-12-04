---
pr: 4990
title: "fix(soup): scope property groups to canonical entity types"
date: 2026-07-17
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test.rs"
severity: user-facing
source: backfilled
---

# fix(soup): scope property groups to canonical entity types

[#4990](https://github.com/macro-inc/macro/pull/4990), merged 2026-07-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes an issue with properties grouping which can cause the same thing to exist in multiple bins. e.g. 

```
   same entity ID | DOCUMENT | Status | Not Started
   same entity ID | TASK     | Status | In Progress
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
