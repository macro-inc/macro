---
pr: 8226
title: "fix(desktop): let hosted connector consent load in its iframe on macOS"
date: 2026-10-18
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/tauri/navigation_plugin/src/lib.rs"
  - "apps/web/tauri/navigation_plugin/src/tests.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
severity: user-facing
source: "written"
---

# fix(desktop): let hosted connector consent load in its iframe on macOS

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#8226](https://github.com/macro-inc/macro/pull/8226), merged 2026-10-18.

## Symptom

On macOS, clicking Connect for an agent tool could leave the app covered by an empty overlay until relaunch.

## Root cause

`MacroNavigationPlugin` classified the hosted connector iframe load as external. The macOS webview invoked the navigation handler for subframes, so the plugin canceled the iframe and opened the URL in the browser.

## Fix

`navigation_plugin/src/lib.rs` adds an embedded navigation classification, and the Tauri app registers hosted connector consent document. The iframe can load in place while new-window requests for that URL still open externally.

## How it was found

Repeated desktop attempts were followed by cold starts, with no browser error or connect webhook. The web flow still worked.

## Prevention

`apps/web/tauri/navigation_plugin/src/tests.rs` covers embedded navigation and external new-window handling.

## Prior art

None found.
