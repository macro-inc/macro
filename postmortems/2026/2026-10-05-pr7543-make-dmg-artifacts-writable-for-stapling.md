---
pr: 7543
title: "fix(ci): make DMG artifacts writable for stapling"
date: 2026-10-05
area: "ci"
crates: []
paths:
  - ".github/workflows/build_desktop_on_tag.yml"
  - ".github/workflows/build_dmg_on_tag.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/collect_dmg.sh"
severity: ci
source: backfilled
---

# fix(ci): make DMG artifacts writable for stapling

[#7543](https://github.com/macro-inc/macro/pull/7543), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Make copied Nix DMGs writable so stapler can attach Apple's accepted notarization ticket instead of failing with error 73.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
