---
pr: 5550
title: "fix(ci): use Apple linker for macOS desktop"
date: 2026-08-10
area: "ci"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: ci
source: enriched
---

# fix(ci): use Apple linker for macOS desktop

[#5550](https://github.com/macro-inc/macro/pull/5550), merged 2026-08-10.

## Symptom

The macOS arm64 CI build stopped with SIGTRAP while linking the desktop binary.

## Root cause

The final Cargo link used Nix's cctools linker, which crashed on the large desktop
binary on the macOS 15 runner.

## Fix

`nix/tauri-desktop.nix` sets the aarch64 Darwin linker to the runner's `/usr/bin/clang`.
The final link uses Apple's toolchain in the signing build.

## How it was found

The build failure was a SIGTRAP on the macOS arm64 CI runner.

## Prevention

No new regression test added.

## Prior art

None found.
