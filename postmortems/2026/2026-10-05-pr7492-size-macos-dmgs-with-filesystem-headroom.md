---
pr: 7492
title: "fix(ci): size macOS DMGs with filesystem headroom"
date: 2026-10-05
area: "ci"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: ci
source: enriched
---

# fix(ci): size macOS DMGs with filesystem headroom

[#7492](https://github.com/macro-inc/macro/pull/7492), merged 2026-10-05.

## Symptom

macOS packaging intermittently ran out of space while copying the app into its disk image.

## Root cause

Automatic APFS image sizing could underestimate the required space, including sparse file logical sizes and filesystem overhead.

## Fix

Measure logical app bytes in `nix/tauri-desktop.nix`, round up to MiB and add 25% plus 64 MiB of headroom. Pass the calculated APFS image size explicitly to `hdiutil`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
