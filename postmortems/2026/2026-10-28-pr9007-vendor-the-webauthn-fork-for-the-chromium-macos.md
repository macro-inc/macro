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
source: backfilled
---

# fix(desktop): vendor the webauthn fork for the Chromium macOS build

[#9007](https://github.com/macro-inc/macro/pull/9007), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Every desktop release tag cut since #8540 (v2026.10.27.0, .1, .2) failed in the macOS DMG build:

```
macro-tauri-desktop-cef-app> error: no matching package named `async-stream` found
  required by package `webauthn-authenticator-rs` (beeper/webauthn-rs)
  ... path dependency `app` of package `macro-desktop-cef`
```

The macOS release builds `apps/web/tauri/desktop-cef`, a separate Cargo workspace with its own `Cargo.lock` and Nix vendor dir, over the shared `src-tauri` crate. #8540 added the webauthn fork to `src-tauri` and updated the wry workspace's lockfile and vendor hashes, but not desktop-cef's. Nix builds offline, so the new crates were missing from the CEF vendor dir. The AppImage build kept passing because it uses the other lockfile, and nothing on PRs builds desktop-cef.

## Fix

- Regenerate `desktop-cef/Cargo.lock` against the current `src-tauri` manifests.
- `nix/tauri-desktop.nix`: share the webauthn `outputHashes` entry and the device-catalog checkout fix between both Tauri vendor dirs.
- Add a `tauri-cargo-lockfiles` Nix check (x86_64-linux) that runs `cargo metadata --locked --offline` on both Tauri workspaces against their own vendor dirs. A stale lockfile or a git dependency missing from a vendor dir fails it in a few minutes on Linux, without a macOS build. On `main`'s lockfile it fails with the same webauthn error the release hit.
- Add a `check tauri lockfiles` PR workflow that runs the check when `apps/web/tauri/**`, crate manifests, the root `Cargo.toml`, the desktop Nix file, or the flake changes.
- Document the two-lockfile rule in `desktop-cef/AGENTS.md`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
