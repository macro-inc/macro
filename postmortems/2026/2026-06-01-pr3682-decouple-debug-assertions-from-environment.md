---
pr: 3682
title: "fix(tauri): decouple debug assertions from environment"
date: 2026-06-01
area: "tauri"
crates: []
paths:
  - "js/app/justfile"
  - "js/app/tauri/src-tauri/.gitignore"
  - "js/app/tauri/src-tauri/build.rs"
  - "js/app/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(tauri): decouple debug assertions from environment

[#3682](https://github.com/macro-inc/macro/pull/3682), merged 2026-06-01.

## Symptom

A local iOS production build could point at the development servers.

## Root cause

The native environment choice depended on debug assertions, which did not represent the intended server environment.

## Fix

Write an explicit development or production marker from the Tauri build hooks and load it in `tauri/src-tauri/build.rs`, defaulting to production for a missing marker. Add separate iOS development, production testing, and release recipes in `js/app/justfile`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
