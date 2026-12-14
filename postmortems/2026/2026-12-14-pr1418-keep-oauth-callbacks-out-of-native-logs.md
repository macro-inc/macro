---
pr: 1418
title: "fix(tauri): keep OAuth callbacks out of native logs"
date: 2026-12-14
area: "tauri"
crates:
  - "apps/web/tauri/navigation_plugin"
  - "apps/web/tauri/src-tauri"
paths:
  - "apps/web/tauri/navigation_plugin/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/logging.rs"
  - "apps/web/tauri/src-tauri/src/logging/test.rs"
  - "apps/web/tauri/src-tauri/src/test.rs"
severity: user-facing
source: written
---

# fix(tauri): keep OAuth callbacks out of native logs

[#1418](https://github.com/macro-inc/macro-internal/pull/1418).

## Symptom

With debug tracing enabled, native logs could contain authorization codes
or tokens from deep links and browser navigation.

## Root cause

The single-instance handler logged every launch argument. Navigation spans
captured full URL arguments and returned destinations. Query parser and
opener errors could also include input data. In debug builds on Linux and
Windows, the deep-link plugin warns with the full URL for unknown schemes.

## Fix

Drop the argument dump and URL tracing. Keep the existing query fallback
and report opener failures with a fixed message. Filter the deep-link
implementation's warning even when verbose logging is enabled.

## How it was found

A source audit followed callbacks from launch and webview navigation
through URL classification and external browser dispatch.

## Prevention

The navigation test captures span creation and events at trace level.
It checks that synthetic query, fragment and token values stay out of logs.
A filter test checks that the plugin warning stays suppressed at trace level.

## Prior art

- `bf5017c4cb7` kept sign-in codes out of traces across the authentication flow.
- [#682](https://github.com/macro-inc/macro-internal/pull/682) covered both implicit span fields and explicit log messages in authentication handlers.
