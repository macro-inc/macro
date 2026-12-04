---
pr: 7492
title: "fix(ci): size macOS DMGs with filesystem headroom"
date: 2026-10-05
area: "ci"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: ci
source: backfilled
---

# fix(ci): size macOS DMGs with filesystem headroom

[#7492](https://github.com/macro-inc/macro/pull/7492), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Size macOS DMGs from logical app bytes with explicit APFS headroom to prevent intermittent packaging failures, validated with three signed-app builds and a sparse-file fixture.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
