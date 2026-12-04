---
pr: 13809
title: "fix(desktop): build the macOS app again after the window close handler"
date: 2026-12-04
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/src-tauri/src/desktop/main_window.rs"
severity: ci
source: written
---

# fix(desktop): build the macOS app again after the window close handler

[#13809](https://github.com/macro-inc/macro/pull/13809), merged _not yet_.

## Symptom

The macOS desktop app stopped compiling on main: `no method named get_webview found for reference &AppHandle` in `src/desktop/main_window.rs`.

## Root cause

#13797's last commit added a guard calling `Manager::get_webview`, which Tauri compiles only with its `unstable` feature; the app does not enable it. PR CI builds no macOS target, and the PR merged before the macOS QA run on that commit finished.

## Fix

Call `get_webview_window`, which is stable and already used by `reveal`.

## How it was found

The Desktop QA macOS run dispatched on #13797's head failed at "Build macOS app with Nix".

## Prevention

Before handing off a change to macOS-only code (`cfg(target_os = "macos")`), wait for a Desktop QA macOS run on the final commit: nothing else in PR CI compiles it.

## Prior art

- [#13797](https://github.com/macro-inc/macro/pull/13797) added the close handler this fixes.
