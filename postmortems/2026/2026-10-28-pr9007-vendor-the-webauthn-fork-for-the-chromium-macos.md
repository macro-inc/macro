---
pr: 9007
title: "fix(desktop): vendor the webauthn fork for the Chromium macOS build"
date: 2026-10-28
area: "desktop"
crates:
  - "web"
paths:
  - ".github/workflows/check_tauri_lockfiles.yml"
  - ".github/workflows/export-ci-telemetry.yml"
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/desktop-cef/Cargo.lock"
  - "nix/tauri-desktop.nix"
  - "tooling/xtask/crates/xtask_workflows/src/workflows.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/check_tauri_lockfiles.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/export_ci_telemetry.rs"
severity: user-facing
source: enriched
---

# fix(desktop): vendor the webauthn fork for the Chromium macOS build

[#9007](https://github.com/macro-inc/macro/pull/9007), merged 2026-10-28.

## Symptom

The Chromium macOS DMG release build failed offline with a missing `async-stream` dependency.

## Root cause

The shared Tauri crate added the WebAuthn fork, but the separate `desktop-cef` workspace's lockfile and vendor configuration did not reflect it.

## Fix

The Chromium lockfile is refreshed and `nix/tauri-desktop.nix` shares the fork's vendoring inputs across both builds. The CI workflow checks both workspaces before a release.

## How it was found

Desktop tag builds failed while resolving the new dependency.

## Prevention

`check_tauri_lockfiles.yml` runs the Nix check that resolves both lockfiles with locked, offline metadata.

## Prior art

- [#8540](https://github.com/macro-inc/macro/pull/8540): Added the fork dependency to the shared Tauri crate.
