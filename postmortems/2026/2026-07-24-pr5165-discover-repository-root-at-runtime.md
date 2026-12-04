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
source: backfilled
---

# fix(xtask): discover repository root at runtime

[#5165](https://github.com/macro-inc/macro/pull/5165), merged 2026-07-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR changes hakari to discover the cargo manifest path at runtime instead of compile time. There was previously an issue where the manifest path could become cached leading to failures because the binary is looking for a path that does not exist

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
