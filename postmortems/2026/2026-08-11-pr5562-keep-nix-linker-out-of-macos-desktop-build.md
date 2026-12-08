---
pr: 5562
title: "fix(ci): keep Nix linker out of macOS desktop build"
date: 2026-08-11
area: "ci"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: ci
source: enriched
---

# fix(ci): keep Nix linker out of macOS desktop build

[#5562](https://github.com/macro-inc/macro/pull/5562), merged 2026-08-11.

## Symptom

The macOS DMG build had a CI linker problem.

## Root cause

The Cargo linker setting selected Apple Clang directly, but Clang still resolved `ld` through `PATH`, where the Nix wrapper could intercept it.

## Fix

Add an Apple linker wrapper in `nix/tauri-desktop.nix` that puts system tools first and invokes `/usr/bin/clang` with `/usr/bin` as a tool search path. Use that wrapper for the Apple Silicon Cargo target.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
