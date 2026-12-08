---
pr: 13797
title: "fix(desktop): hide Macro instead of quitting when its window closes on macOS"
date: 2026-12-04
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop/main_window.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: written
---

# fix(desktop): hide Macro instead of quitting when its window closes on macOS

[#13797](https://github.com/macro-inc/macro/pull/13797), merged _not yet_.

## Symptom

On macOS, closing the Macro window (its close button, Cmd+W on the last tab, Window > Close Window) quit the app instead of hiding it as macOS apps do.

## Root cause

Nothing handled a window's close request. The runtime closed the last window, found no windows left and requested an exit, which the updater's `on_exit_requested` allows unless an update is installing. No hide-on-close was ever implemented, so this was not a code regression; Cmd+W closing the window on the last tab (#10518) makes it easier to hit.

## Fix

On macOS a startup window's `CloseRequested` is prevented and the app hidden (`hide_instead_of_closing` in `src/desktop/main_window.rs`). `RunEvent::Reopen` with no visible windows calls the existing `reveal`. Quit paths set the runtime's `exiting` flag before closing windows, so they skip `CloseRequested` and still quit.

## How it was found

Bug report; code reading of `lib.rs`, `main_window.rs` and the CEF runtime's `request_window_close` / `exit_if_done` (no production evidence: the Datadog MCP was unreachable).

## Prevention

No automated test: the handler needs a live macOS event loop. The macOS QA workflow builds and launches the branch.

## Prior art

- [#10518](https://github.com/macro-inc/macro/pull/10518) moved Cmd+W to close tabs, then the window on the last tab; that window close then quit the app.
- [#10181](https://github.com/macro-inc/macro/pull/10181) added `reveal` for relaunches; the Dock reopen reuses it.
- [#7979](https://github.com/macro-inc/macro/pull/7979) saves window geometry on `ExitRequested`; hiding moves nothing, and a later quit still saves it.
- [#11929](https://github.com/macro-inc/macro/pull/11929) installs and relaunches on quit; quitting never goes through `CloseRequested`, so it is unaffected.
