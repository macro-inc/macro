---
pr: 7451
title: "fix(nix): keep pptx_engine's fonts and shape definitions in deploy sources"
date: 2026-10-04
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(nix): keep pptx_engine's fonts and shape definitions in deploy sources

[#7451](https://github.com/macro-inc/macro/pull/7451), merged 2026-10-04.

## Symptom

Main deploy builds failed compiling `pptx_engine` with missing embedded font and shape-definition files.

## Root cause

The source filter in `nix/cloud-storage.nix` dropped `.ttf` and `.xml` assets used by the crate's `include_bytes!` calls.

## Fix

The Nix asset filter includes those extensions. The font files and preset shapes are available inside the build sandbox.

## How it was found

The deploy compiler reported missing files at the embedded font paths.

## Prevention

No new regression test added.

## Prior art

- [#7440](https://github.com/macro-inc/macro/pull/7440): added the presentation engine and its embedded files.
