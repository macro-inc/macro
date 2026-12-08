---
pr: 11305
title: "fix(desktop): load only the app's own origins in the native webviews"
date: 2026-11-18
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/tauri/navigation_plugin/src/lib.rs"
  - "apps/web/tauri/navigation_plugin/src/tests.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/test.rs"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
  - "apps/web/tauri/src-tauri/tauri.ios.conf.json"
severity: user-facing
source: "written"
---

# fix(desktop): load only the app's own origins in the native webviews

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#11305](https://github.com/macro-inc/macro/pull/11305), merged 2026-11-18.

## Symptom

A third-party connection page could load in the app's native webview.

## Root cause

The Tauri navigation plugin allowed an exception for the connection page, and the native navigation callback did not distinguish iframe requests from top-level requests.

## Fix

Limit native webview navigation to app-owned origins. Use the system browser for the connector flow in the retired connector’s `connect-ui.ts`.

## How it was found

_not recorded_

## Prevention

Update navigation coverage in `apps/web/tauri/navigation_plugin/src/tests.rs` and `src-tauri/src/test.rs`.

## Prior art

- [#8226](https://github.com/macro-inc/macro/pull/8226): Added the native webview exception for the connector page.
