---
pr: 8317
title: "fix(desktop): provide deep-link registration runtime dependency"
date: 2026-10-28
area: "desktop"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: backfilled
---

# fix(desktop): provide deep-link registration runtime dependency

[#8317](https://github.com/macro-inc/macro/pull/8317), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The Nix desktop app can fail to register deep links because `update-desktop-database` is missing from its runtime `PATH`.

## Fix

Add `desktop-file-utils` to the wrapped Linux desktop app’s `PATH`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
