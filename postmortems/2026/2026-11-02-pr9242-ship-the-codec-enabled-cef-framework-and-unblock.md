---
pr: 9242
title: "fix(desktop): ship the codec-enabled CEF framework and unblock unpinned builds"
date: 2026-11-02
area: "desktop"
crates:
  - "web"
paths:
  - ".github/workflows/build_cef_codecs.yml"
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/desktop-cef/cef-codecs.json"
  - "nix/tauri-desktop.nix"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_cef_codecs/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/build_cef_codecs.sh"
severity: user-facing
source: enriched
---

# fix(desktop): ship the codec-enabled CEF framework and unblock unpinned builds

[#9242](https://github.com/macro-inc/macro/pull/9242), merged 2026-11-02.

## Symptom

The macOS codec archive lacked the Chromium framework binary. An empty configured archive checksum also blocked Nix evaluation for desktop releases.

## Root cause

The codec workflow built `cefsimple`, while the distribution script copies the framework from `cefclient.app`. The Nix pin assumed a populated checksum.

## Fix

Build `cefclient` and fail before upload when the archive lacks the required binary. Adjust the desktop pin handling while the codec artifact is unavailable.

## How it was found

The produced archive contained headers but no framework.

## Prevention

Added archive validation in `build_cef_codecs.yml` and updated `xtask_workflows/src/workflows/build_cef_codecs/test.rs`.

## Prior art

- [#9222](https://github.com/macro-inc/macro/pull/9222): Introduced the codec-enabled desktop build.
