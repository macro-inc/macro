---
pr: 5165
title: "fix(xtask): discover repository root at runtime"
date: 2026-07-24
area: "xtask"
crates: []
paths:
  - "tooling/xtask/crates/xtask_paths/src/lib.rs"
  - "tooling/xtask/crates/xtask_paths/src/test.rs"
severity: internal
source: enriched
---

# fix(xtask): discover repository root at runtime

[#5165](https://github.com/macro-inc/macro/pull/5165), merged 2026-07-24.

## Symptom

A cached xtask binary could fail when its build checkout path no longer existed.

## Root cause

`xtask_paths` derived the root from the compile-time `CARGO_MANIFEST_DIR`.

## Fix

`tooling/xtask/crates/xtask_paths/src/lib.rs` finds the root by walking ancestors of the invocation directory, with the executable directory as a fallback. Packaged callers can still provide a root override.

## How it was found

_not recorded_

## Prevention

`tooling/xtask/crates/xtask_paths/src/test.rs` tests nested-directory discovery, typed paths, unsafe path syntax, and missing path errors.

## Prior art

None found.
