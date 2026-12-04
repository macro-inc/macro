---
pr: 9160
title: "fix(nix): build aws-lc-sys with the cc builder for Android targets"
date: 2026-10-30
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(nix): build aws-lc-sys with the cc builder for Android targets

[#9160](https://github.com/macro-inc/macro/pull/9160), merged 2026-10-30.

## Symptom

Android builds in the development shell failed because the build could not find the NDK or the Unix Makefiles build program.

## Root cause

The Android shell inherited the default CMake builder setting for `aws-lc-sys`, which made CMake locate the NDK independently.

## Fix

In `nix/cloud-storage.nix`, disable that builder flag for each Android target. The dependency uses the C compiler builder with the NDK's clang.

## How it was found

The local build failed during Android offline and update qualification.

## Prevention

No new regression test added.

## Prior art

None found.
