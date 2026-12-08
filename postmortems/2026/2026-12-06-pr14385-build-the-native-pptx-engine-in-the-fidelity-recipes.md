---
pr: 14385
title: "fix(tooling): build the native pptx engine in the fidelity recipes after the crate reorg (MACRO-7959)"
date: 2026-12-06
area: "tooling"
crates:
  - "pptx_native_engine"
paths:
  - "tooling/just/pptx.just"
  - "crates/engines/pptx/pptx_engine/AGENTS.md"
  - "crates/engines/pptx/pptx_engine/src/chart/AGENTS.md"
  - "crates/engines/font_db/AGENTS.md"
  - "crates/engines/docx/docx_engine/AGENTS.md"
severity: internal
source: written
---

# fix(tooling): build the native pptx engine in the fidelity recipes after the crate reorg (MACRO-7959)

[#14385](https://github.com/macro-inc/macro/pull/14385).

## Symptom

After the crate reorg, `just pptx-cli`, `pptx-score` and `pptx-loop` failed to build the `pptx_corpus` binary. The `cargo test -p pptx_engine` command in the engine's `AGENTS.md` tested the wasm crate instead of the engine.

## Root cause

#10111 renamed the native packages to `pptx_native_engine` and `docx_native_engine` and kept their library names. The old package names now belong to the wasm crates. The reorg moved paths in the recipes and docs but kept their `-p` package names.

## Fix

The recipe and the four `AGENTS.md` commands name the native packages.

## How it was found

Updating scripts for the reorg: `cargo pkgid -p pptx_engine` resolved to `crates/engines/pptx/pptx_engine_wasm`.

## Prevention

`just pptx-loop` ran end to end on this branch. A package rename should search for `-p <old name>` as well as old paths.

## Prior art

#10111 itself, whose move maps (`tooling/scripts/crate_moves/maps/17-engines.txt`) rewrote paths but not package names. No earlier postmortem covers a package rename.
