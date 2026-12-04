---
pr: 849
title: "fix(soup): skip returning channels for now"
date: 2026-01-08
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/soup/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix(soup): skip returning channels for now

[#849](https://github.com/macro-inc/macro/pull/849), merged 2026-01-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Omit the communications iterator from the result chain in `soup/src/domain/service.rs`. Soup now combines the main and email results without returning channel entries.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
