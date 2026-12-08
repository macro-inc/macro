---
pr: 3059
title: "fix[tauri]: make xcode project build"
date: 2026-05-04
area: "unknown"
crates: []
paths:
  - "js/app/tauri/src-tauri/gen/apple/app.xcodeproj/project.pbxproj"
  - "js/app/tauri/src-tauri/gen/apple/project.yml"
severity: user-facing
source: enriched
---

# fix[tauri]: make xcode project build

[#3059](https://github.com/macro-inc/macro/pull/3059), merged 2026-05-04.

## Symptom

The generated Tauri Xcode project failed to build.

## Root cause

The generated project listed `libapp.a` as a resource, and the project definition included all files under `Externals`.

## Fix

`project.yml` excludes static archives under `Externals`. `project.pbxproj` drops the archive resource reference and updates source file references.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
