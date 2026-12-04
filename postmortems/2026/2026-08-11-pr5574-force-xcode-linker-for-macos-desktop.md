---
pr: 5574
title: "fix(ci): force Xcode linker for macOS desktop"
date: 2026-08-11
area: "ci"
crates: []
paths:
  - ".github/workflows/build_desktop_on_tag.yml"
  - ".github/workflows/build_dmg_on_tag.yml"
  - "nix/tauri-desktop.nix"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/build_dmg.sh"
severity: ci
source: backfilled
---

# fix(ci): force Xcode linker for macOS desktop

[#5574](https://github.com/macro-inc/macro/pull/5574), merged 2026-08-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

fix dmg linker CI

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
