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
source: enriched
---

# fix(ci): force Xcode linker for macOS desktop

[#5574](https://github.com/macro-inc/macro/pull/5574), merged 2026-08-11.

## Symptom

The macOS desktop DMG build failed at linking in CI.

## Root cause

The DMG build did not force the Apple linker, so the build could use the Nix linker.

## Fix

`nix/tauri-desktop.nix` selects the Apple linker with `xcrun` and checks that it is executable and outside the Nix store. The DMG workflows and their generator run an Apple-linker smoke build before packaging.

## How it was found

The macOS DMG CI job reported a linker failure.

## Prevention

`nix/tauri-desktop.nix` adds the `tauri-desktop-apple-linker-smoke` package and the tag workflows run it.

## Prior art

None found.
