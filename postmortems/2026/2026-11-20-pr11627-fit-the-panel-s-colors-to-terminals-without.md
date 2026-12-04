---
pr: 11627
title: "fix(macrod): fit the panel's colors to terminals without truecolor"
date: 2026-11-20
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/tui/herdr_pane.rs"
  - "crates/coding_agent_worker/src/tui/runner.rs"
  - "crates/coding_agent_worker/src/tui/ui.rs"
  - "crates/coding_agent_worker/src/tui/ui/color_support.rs"
  - "crates/coding_agent_worker/src/tui/ui/color_support/test.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): fit the panel's colors to terminals without truecolor

[#11627](https://github.com/macro-inc/macro/pull/11627), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

macrod's theme is 24-bit RGB. macOS Terminal.app before macOS 26 has no truecolor and reads the numbers in RGB escapes as separate SGR attributes, so the panel paints solid teal and flashes as cells repaint. This was reproduced with the released macrod in Terminal.app on macOS 14 (`TERM=xterm-256color`, `TERM_PROGRAM=Apple_Terminal`, no `COLORTERM`).

Macro task: https://macro.com/app/task/01a1b21f-a552-71ca-b62a-abe61ce48cc7

## Fix

- `tui/ui/color_support.rs`: `ColorSupport::detect` reads `COLORTERM`, `TERM_PROGRAM` and `TERM` once. Truecolor if `COLORTERM` says so or the program is known to take RGB, 256 colors for Terminal.app or a `*256color` `TERM`, and 16 colors otherwise. Windows consoles with no `TERM` count as truecolor.
- `fit_buffer` maps every drawn cell's RGB to the nearest xterm-256 cube or gray entry, or to one of the 16 named colors. Truecolor terminals are unchanged.
- 16-color terminals use an explicit table that keeps each theme color's role (error stays red, success green). `TERM` values of truecolor terminals that ssh forwards (kitty, alacritty, foot, wezterm, ghostty) count as truecolor.
- Detection runs once per panel run. Every `terminal.draw` call fits its frame: the quickstart, the main panel and the herdr pane.
- The crate's `AGENTS.md` describes the fitting step.


Checked on macOS 14 in Terminal.app with this branch's macos-x86_64 build: the Quickstart draws in the theme's colors with no teal, including on repaint.

Macro: MACRO-4946

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
