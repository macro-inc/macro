---
pr: 8572
title: "fix(desktop): compile termination callback with CEF"
date: 2026-10-22
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/observability/native-lifecycle.ts"
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop/macrod.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
severity: user-facing
source: enriched
---

# fix(desktop): compile termination callback with CEF

[#8572](https://github.com/macro-inc/macro/pull/8572), merged 2026-10-22.

## Symptom

The macOS DMG build failed with Rust `E0593` when compiling the CEF termination callback.

## Root cause

The CEF Tauri fork expects the webview and termination details, but the registered callback used the regular fork's one-argument signature.

## Fix

The native code registers the CEF-specific callback signature and shares the existing recovery implementation with the other builds. The native lifecycle documentation describes the supported termination events.

## How it was found

The macOS release build reported the closure arity error.

## Prevention

No new regression test added.

## Prior art

- [#8354](https://github.com/macro-inc/macro/pull/8354): Added webview termination diagnostics and recovery.
