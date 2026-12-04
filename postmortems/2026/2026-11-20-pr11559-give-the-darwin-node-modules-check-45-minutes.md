---
pr: 11559
title: "fix(ci): give the Darwin node_modules check 45 minutes"
date: 2026-11-20
area: "ci"
crates: []
paths:
  - ".github/workflows/check_node_modules_nix.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/check_node_modules_nix.rs"
severity: ci
source: backfilled
---

# fix(ci): give the Darwin node_modules check 45 minutes

[#11559](https://github.com/macro-inc/macro/pull/11559), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The macOS `check Darwin node_modules nix` job normally takes 11-13 minutes, but on a cold runner it downloads about 375 MiB of macOS toolchain from the public Nix cache. Tonight that ran at about 300 KiB/s, and the job hit its limit three times in a row (15 minutes twice, then 25) with inputs identical to runs that passed. This raises only that job's limit to 45 minutes, in the generator and the generated workflow; a /nix cache volume for the macOS runner would be the lasting fix and is left out.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
