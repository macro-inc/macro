---
pr: 12213
title: "fix(desktop): ignore CEF's placeholder page and DevTools in page-load hooks"
date: 2026-11-25
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/desktop-cef/Cargo.lock"
  - "apps/web/tauri/desktop-cef/Cargo.toml"
  - "flake.lock"
  - "flake.nix"
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix(desktop): ignore CEF's placeholder page and DevTools in page-load hooks

[#12213](https://github.com/macro-inc/macro/pull/12213), merged 2026-11-25.

## Symptom

CEF could report the startup placeholder or a DevTools load as a Tauri webview page load.

## Root cause

The runtime load handler did not exclude the placeholder navigation or browsers that the webview did not own.

## Fix

Pin the CEF Tauri dependencies in `apps/web/tauri/desktop-cef/Cargo.toml` to a patched load handler. Update the CLI flake input and vendored source hash in `nix/tauri-desktop.nix`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
