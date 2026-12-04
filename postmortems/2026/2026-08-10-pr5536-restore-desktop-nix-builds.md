---
pr: 5536
title: "fix(ci): restore desktop Nix builds"
date: 2026-08-10
area: "ci"
crates: []
paths:
  - ".github/workflows/check_node_modules_nix.yml"
  - "justfile"
  - "nix/tauri-desktop.nix"
  - "tooling/scripts/update-node-modules-hash.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/check_node_modules_nix.rs"
severity: ci
source: backfilled
---

# fix(ci): restore desktop Nix builds

[#5536](https://github.com/macro-inc/macro/pull/5536), merged 2026-08-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes an issue where the nix hash could drift though unpinned wasm bindgen, fixing desktop builds in CI

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
