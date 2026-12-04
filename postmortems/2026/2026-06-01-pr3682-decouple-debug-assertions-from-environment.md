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
source: backfilled
---

# fix(tauri): decouple debug assertions from environment

[#3682](https://github.com/macro-inc/macro/pull/3682), merged 2026-06-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Running `cargo tauri ios build` should point at prod servers, but, because we were gating on debug assertions instead of environment variable, it was pointing at dev when testing locally. Introduced actual prod vs dev environment variable for tauri ios builds.

Also introduced new `just` recipes for building/running ios tauri.

local dev:
`just ios-dev`

prod-facing, no auto-update:
`just ios-build-no-update`

release:
`just ios-build`

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
