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
source: backfilled
---

# fix(desktop): ship the codec-enabled CEF framework and unblock unpinned builds

[#9242](https://github.com/macro-inc/macro/pull/9242), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

The codec CEF build published an archive with headers but no `Chromium Embedded Framework.framework`: on macOS, CEF's `make_distrib.py` copies the framework out of `cefclient.app`, and the workflow built only `cefsimple`. Separately, `main` pins `cef-codecs.json` with an empty `sha256`, which made Nix evaluation of the macOS app fail, so the next tagged desktop release would not build.

## Fix

- Build `cefclient` in the `Build CEF with codecs` workflow, and refuse to upload an archive without the framework binary. The earlier `args.gn` check is fixed to match its unspaced `key=value` format.
- While `sha256` is empty, Nix warns and builds with the CDN CEF (the previous behaviour) instead of failing; once the hash is set, the codec build is embedded as before. The `cef` crate version check still fails evaluation on a mismatch.
- The workflow's run on this PR publishes the rebuilt archive, and `cef-codecs.json` pins its sha256, so the macOS app embeds it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
