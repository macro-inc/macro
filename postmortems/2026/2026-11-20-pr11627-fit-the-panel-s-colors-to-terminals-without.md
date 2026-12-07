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
source: enriched
---

# fix(macrod): fit the panel's colors to terminals without truecolor

[#11627](https://github.com/macro-inc/macro/pull/11627), merged 2026-11-20.

## Symptom

The terminal panel could render solid teal and flash on redraw in macOS Terminal without truecolor.

## Root cause

Panel rendering always emitted 24-bit RGB, which that terminal interpreted as unrelated attributes.

## Fix

`color_support.rs` detects terminal color capability once and fits RGB cells to the available palette. The main panel, quickstart, and Herdr pane apply that conversion before rendering.

## How it was found

The released panel reproduced the behavior in macOS 14 Terminal.

## Prevention

`crates/coding_agent_worker/src/tui/ui/color_support/test.rs` adds color support coverage.

## Prior art

None found.
