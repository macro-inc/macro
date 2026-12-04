---
pr: 971
title: "fix(tauri): only append is_mobile if it doesn't already exist"
date: 2026-01-13
area: "tauri"
crates: []
paths:
  - "js/app/tauri/navigation_plugin/src/lib.rs"
  - "js/app/tauri/navigation_plugin/src/tests.rs"
severity: user-facing
source: backfilled
---

# fix(tauri): only append is_mobile if it doesn't already exist

[#971](https://github.com/macro-inc/macro/pull/971), merged 2026-01-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The frontend of the mobile app has changed to include the is_mobile query param, the tauri backend was previously adding this parameter.
This was causing the server to fail deserialization because there is_mobile parameter exists 2 times.

This PR changes the tauri backend behaviour to only append the query param if it does not already exist.

There are unit tests for this behaviour


- **prevent adding duplicate query string**
- **add tests**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/tauri/navigation_plugin/src/tests.rs`

## Prior art

_not recorded_
