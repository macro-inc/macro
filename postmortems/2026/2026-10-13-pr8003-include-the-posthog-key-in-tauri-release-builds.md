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
source: backfilled
---

# fix(desktop): include the PostHog key in Tauri release builds

[#8003](https://github.com/macro-inc/macro/pull/8003), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `nix eval --impure` of the frontend derivation with a sentinel key: `"VITE_POSTHOG_API_KEY":"phc_test_sentinel"` lands in the derivation env, and the drv hash differs from the unset build. `.#tauri-desktop-appimage` evaluates clean.
- `just check` passes; `cargo clippy -p xtask_workflows` clean; `cargo x workflows` is drift-free.
- **Not** run locally: a full AppImage/DMG build — from-source wasm + Rust + Vite doesn't fit on this machine's disk. The fix takes effect on the next tagged desktop build, where the new guards will fail the build rather than ship flags-off.

## Prior art

_not recorded_
