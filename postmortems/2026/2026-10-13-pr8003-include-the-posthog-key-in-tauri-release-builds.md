---
pr: 8003
title: "fix(desktop): include the PostHog key in Tauri release builds"
date: 2026-10-13
area: "desktop"
crates: []
paths:
  - ".github/workflows/build_appimage_on_tag.yml"
  - ".github/workflows/build_desktop_on_tag.yml"
  - ".github/workflows/build_dmg_on_tag.yml"
  - "nix/tauri-desktop.nix"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_appimage_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_dmg_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/build_appimage.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/build_dmg.sh"
severity: user-facing
source: enriched
---

# fix(desktop): include the PostHog key in Tauri release builds

[#8003](https://github.com/macro-inc/macro/pull/8003), merged 2026-10-13.

## Symptom

Desktop release builds treated feature flags as off because their analytics client never initialized.

## Root cause

`initializePosthog` returned early without a project key, and the Nix frontend derivation did not receive the environment setting at build time.

## Fix

Pass the analytics setting to the frontend derivation in `nix/tauri-desktop.nix` and through the desktop release workflows. Enable impure evaluation for the AppImage to read that setting.

## How it was found

_not recorded_

## Prevention

The desktop release workflow checks that the build-time key variable is set.

## Prior art

None found.
