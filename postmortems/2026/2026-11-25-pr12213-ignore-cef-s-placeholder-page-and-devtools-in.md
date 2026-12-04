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
source: backfilled
---

# fix(desktop): ignore CEF's placeholder page and DevTools in page-load hooks

[#12213](https://github.com/macro-inc/macro/pull/12213), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

The CEF runtime's load handler fired Tauri's `on_page_load` for loads that are not the webview's own page:

- the `data:` placeholder every webview is created at before its real navigation, on every webview start in the macOS app;
- browsers the webview does not own, such as a DevTools window in a Chrome style browser (Windows and Linux CEF; on macOS DevTools opens without the webview's client).

A plugin that reads `on_page_load` (the HTTP plugin's cached `Origin`, for one) would take either as the webview's current page.

## Fix

- Pin desktop-cef's Tauri crates to macro-inc/tauri `92842818` (macro-inc/tauri#4), which skips both in the load handler.
- Bump the vendored source hash in `nix/tauri-desktop.nix` and the `tauri-cef` flake input that builds the CEF Tauri CLI.
- Update the checkout path in `desktop-cef/AGENTS.md`.

Nothing in this repo or the Tauri plugins at their pinned revisions listens to `on_page_load`, so no consumer loses events it relied on. The pin points at the fork PR's head; it moves to the merged commit once that PR lands.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
