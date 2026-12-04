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
source: backfilled
---

# fix(soup): Soup ast does not support getting non task documents

[#2564](https://github.com/macro-inc/macro/pull/2564), merged 2026-04-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The ast check here for the subtype does not allow a NOT subtype query to work currently

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs`

## Prior art

_not recorded_
