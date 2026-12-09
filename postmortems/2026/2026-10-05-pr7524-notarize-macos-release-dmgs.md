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
source: enriched
---

# fix(ci): notarize macOS release DMGs

[#7524](https://github.com/macro-inc/macro/pull/7524), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

The macOS release workflows did not notarize or staple their DMGs before publishing.

## Fix

`build_dmg_on_tag.rs` adds the shared DMG notarization step to release workflows. `notarize_dmg.sh` submits the image, staples its ticket, and validates it before final checksums and publication.

## How it was found

_not recorded_

## Prevention

The release workflows run `notarize_dmg.sh` and `validate_signed_dmg.sh` to check the final macOS release artifact.

## Prior art

None found.
