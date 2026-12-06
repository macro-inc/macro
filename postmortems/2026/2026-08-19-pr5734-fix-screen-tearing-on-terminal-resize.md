---
pr: 5734
title: "fix(local): fix screen tearing on terminal resize"
date: 2026-08-19
area: "local"
crates: []
paths:
  - "Cargo.lock"
  - "tooling/xtask/crates/xtask_local/Cargo.toml"
  - "tooling/xtask/crates/xtask_local/src/local/stage.rs"
  - "tooling/xtask/crates/xtask_local/src/local/stage/test.rs"
severity: user-facing
source: enriched
---

# fix(local): fix screen tearing on terminal resize

[#5734](https://github.com/macro-inc/macro/pull/5734), merged 2026-08-19.

## Symptom

Resizing the terminal while a local startup spinner was active could tear the screen.

## Root cause

The old spinner path depended on in-place completion and on progress-row clearing that miscounted wrapped width during resize.

## Fix

`xtask_local/Cargo.toml` requires the progress library version with the clearing fix, and `local/stage.rs` caps the spinner draw width. Completion clears the spinner and prints a regular scrollback line.

## How it was found

_not recorded_

## Prevention

`tooling/xtask/crates/xtask_local/src/local/stage/test.rs` checks capped width on wide terminals and width tracking on narrow terminals.

## Prior art

None found.
