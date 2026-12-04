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
source: backfilled
---

# fix(desktop): force CloudKit stapling over TCP

[#8122](https://github.com/macro-inc/macro/pull/8122), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Use scoped macOS PF rules during DMG and updater app stapling so CloudKit ticket requests fall back to HTTP/2, then verify and remove the rules.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
