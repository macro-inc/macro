---
pr: 5581
title: "fix(ci): ignore Nix developer override for DMG linker"
date: 2026-08-12
area: "ci"
crates: []
paths:
  - ".github/workflows/build_desktop_on_tag.yml"
  - "nix/tauri-desktop.nix"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/resolve_desktop_ref.sh"
severity: ci
source: enriched
---

# fix(ci): ignore Nix developer override for DMG linker

[#5581](https://github.com/macro-inc/macro/pull/5581), merged 2026-08-12.

## Symptom

The macOS DMG build could select a Nix linker.

## Root cause

Linker lookup in `nix/tauri-desktop.nix` could honor the Nix developer directory override.

## Fix

Resolve the executable linker from the Apple developer directory and reject Nix paths. Update the manual desktop build workflow so an empty ref override builds the selected branch or tag.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5574](https://github.com/macro-inc/macro/pull/5574): first forced Xcode linker selection for macOS desktop builds.
