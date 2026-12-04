---
pr: 8122
title: "fix(desktop): force CloudKit stapling over TCP"
date: 2026-10-16
area: "desktop"
crates: []
paths:
  - ".github/workflows/build_desktop_on_tag.yml"
  - ".github/workflows/build_dmg_on_tag.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_dmg_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_dmg_on_tag/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/cloudkit_tcp.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/notarize_dmg.sh"
severity: ci
source: enriched
---

# fix(desktop): force CloudKit stapling over TCP

[#8122](https://github.com/macro-inc/macro/pull/8122), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

The packaging workflows did not enforce a TCP transport fallback for CloudKit ticket requests during stapling.

## Fix

Run macOS stapling with temporary packet-filter rules confined to CloudKit ticket traffic and verify cleanup. Apply the common helper to the desktop and DMG workflows generated from `build_dmg_on_tag.rs`.

## How it was found

_not recorded_

## Prevention

Add generated workflow checks in `tooling/xtask/crates/xtask_workflows/src/workflows/build_dmg_on_tag/test.rs`.

## Prior art

- [#7524](https://github.com/macro-inc/macro/pull/7524): Earlier addition of release DMG notarization to the same packaging flow.
