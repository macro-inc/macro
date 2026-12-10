---
pr: 465
title: "fix(build): keep artifacts_core's embedded .js assets in the Rust Nix source"
date: 2026-12-09
area: "build"
crates:
  - "artifacts_core"
paths:
  - "nix/cloud-storage.nix"
severity: ci
source: written
---

# fix(build): keep artifacts_core's embedded .js assets in the Rust Nix source

[#465](https://github.com/macro-inc/macro-internal/pull/465).

## Symptom

Dev's Deploy on Push failed in "Build document-storage-service binaries":
`couldn't read crates/documents/artifacts/core/src/assets/frame-1.js` (and
`runtime-1.js`): No such file or directory.

## Root cause

`artifacts_core` embeds its versioned static page scripts with `include_str!`,
but the Rust source filter in `nix/cloud-storage.nix` keeps only Cargo sources
and a list of asset extensions that has `.mjs` and `.html` but not `.js`, so
`cleanSourceWith` pruned the files before the build.

## Fix

A narrow `artifactsAssetsFilter` keeps `.js` files in that one assets directory,
like `routineCatalogFilter` does for the routine catalog's `.ts` files; matching
every `.js` would pull the web app into the Rust source hash.

## How it was found

The failed deploy run's build log.

## Prevention

None added. PR CI does not build the deploy derivations, so a new embedded
file type only fails at deploy time; this is the same class as the earlier
fixes below.

## Prior art

- #8963 keep proto files in service build sources.
- #9886 / #10137 keep routine programs in the Rust build.
- #9950 keep Rust template stylesheets in the build source.
- #11656 keep the rate limiter's Lua script in Rust deploy sources.
