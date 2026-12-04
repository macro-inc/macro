---
pr: 8090
title: "fix(ci): size desktop runners and alert on native build failures"
date: 2026-10-15
area: "ci"
crates: []
paths:
  - ".github/actionlint.yaml"
  - ".github/workflows/alert-native-build-failures.yml"
  - ".github/workflows/build_appimage_on_tag.yml"
  - ".github/workflows/build_desktop_on_tag.yml"
  - ".github/workflows/build_dmg_on_tag.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_appimage_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_dmg_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/runners.rs"
severity: ci
source: enriched
---

# fix(ci): size desktop runners and alert on native build failures

[#8090](https://github.com/macro-inc/macro/pull/8090), merged 2026-10-15.

## Symptom

A desktop AppImage release job failed, and native build failures lacked the new consolidated notification path.

## Root cause

_not recorded_

## Fix

Desktop build workflows select larger Linux and macOS profiles. `alert-native-build-failures.yml` reports failed or timed-out native build jobs after workflow completion.

## How it was found

The PR checked an observed failed native build and verified the selector returned the AppImage job.

## Prevention

`xtask_workflows/src/workflows/build_desktop_on_tag/test.rs` checks desktop runner and cache declarations.

## Prior art

None found.
