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
source: enriched
---

# fix(tauri): only append is_mobile if it doesn't already exist

[#971](https://github.com/macro-inc/macro/pull/971), merged 2026-01-13.

## Symptom

The server could not deserialize a mobile authentication URL when the frontend had already supplied `is_mobile`.

## Root cause

The Tauri navigation plugin appended `is_mobile` even when it was already present, yielding duplicate query keys.

## Fix

`transform_external_url` in `navigation_plugin/src/lib.rs` appends `is_mobile` only when the key is absent. Existing values and other query parameters are preserved.

## How it was found

_not recorded_

## Prevention

`js/app/tauri/navigation_plugin/src/tests.rs` covers adding the key to an existing query, leaving a queryless URL alone, preserving both boolean values, and retaining other parameters.

## Prior art

None found.
