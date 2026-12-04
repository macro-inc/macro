---
pr: 7524
title: "fix(ci): notarize macOS release DMGs"
date: 2026-10-05
area: "ci"
crates: []
paths:
  - ".github/workflows/build_desktop_on_tag.yml"
  - ".github/workflows/build_dmg_on_tag.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_dmg_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/notarize_dmg.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/validate_signed_dmg.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/vars.rs"
severity: ci
source: backfilled
---

# fix(ci): notarize macOS release DMGs

[#7524](https://github.com/macro-inc/macro/pull/7524), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Notarize and staple macOS DMGs using scoped Doppler credentials before publishing, with Gatekeeper verification and final checksums; validated against Apple locally, all 44 workflow tests, generated workflow checks, and just check.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
