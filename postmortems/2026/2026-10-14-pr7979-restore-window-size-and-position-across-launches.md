---
pr: 7979
title: "fix(desktop): restore window size and position across launches"
date: 2026-10-14
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/Cargo.lock"
  - "apps/web/tauri/src-tauri/Cargo.toml"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/window_state.rs"
severity: user-facing
source: backfilled
---

# fix(desktop): restore window size and position across launches

[#7979](https://github.com/macro-inc/macro/pull/7979), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Reported in #bug-reports: opening the desktop app showed Macro in a tiny window at a seemingly arbitrary spot on screen, while other apps reopen where they were last used.

Nothing persisted the desktop window's geometry, so every launch created the window at the `tauri.conf.json` default (800x600) wherever the OS placed it.

- Register `tauri-plugin-window-state` for the desktop targets via a small `window_state` module, restoring size, position, maximized and fullscreen state. Decorations and visibility are deliberately not persisted (decorations are config-fixed; restoring visibility would re-show/refocus on every launch).
- Also save on `RunEvent::ExitRequested`: the plugin only writes on `RunEvent::Exit`, which the native updater's `app.restart()` path never reaches.
- Pinned `=2.4.1`: 2.5.0 requires tauri 2.12 and the pinned fork is 2.11.5. The Nix desktop build vendors from the same lockfile and needs no `outputHashes` change.
- README note on where the state lives (`.window-state.json` in the app config dir) and how to reset it.

Mobile is unaffected (desktop-only dependency and `#[cfg(desktop)]` module).

## How it was found

_not recorded_

## Prevention

- `cargo check --locked -p app` and `cargo clippy --locked -p app` in `nix develop .#tauri-linux`: no diagnostics from the new code.
- `cargo fmt -p app --check` and `just check` pass.
- Built the Linux debug binary and ran a headless round trip under Xvfb: fresh profile opens at 800x600 @ 0,0 → moved to 300,200 and resized to 1200x800 → closed via `WM_DELETE_WINDOW` → `.window-state.json` records 1200x800 @ 300,200 → relaunch opens at exactly that geometry. Log: <a href="/opt/cursor/artifacts/linux-window-state-roundtrip.log">linux-window-state-roundtrip.log</a>

Not verified here: macOS (the reporter's platform). Please launch, move/resize, quit, and relaunch a macOS build; restoring a fullscreen window triggers the native fullscreen transition at launch.


<div><a href="https://cursor.com/agents/bc-9e34f9bd-7ee4-49c8-a5b8-51fc3d58d20c?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-9e34f9bd-7ee4-49c8-a5b8-51fc3d58d20c&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
