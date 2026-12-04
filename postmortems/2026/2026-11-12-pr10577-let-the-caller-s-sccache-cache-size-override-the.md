---
pr: 10577
title: "fix(nix): let the caller's SCCACHE_CACHE_SIZE override the devshell default"
date: 2026-11-12
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(nix): let the caller's SCCACHE_CACHE_SIZE override the devshell default

[#10577](https://github.com/macro-inc/macro/pull/10577), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The default devshell set `SCCACHE_CACHE_SIZE = "30G"` as a shell attribute. `nix develop` exports attributes over the caller's environment, so a machine that sets its own size (for example one with a dedicated cache disk selected with `SCCACHE_DIR`) still got a 30G cache. Once that cache filled up, every miss also evicted an entry, which caused heavy disk writes during cargo builds.

## Fix

- Remove the `SCCACHE_CACHE_SIZE` attribute and default it in `shellHook` with `export SCCACHE_CACHE_SIZE="${SCCACHE_CACHE_SIZE:-30G}"`. A value from the caller now wins in `nix develop` and `nix develop -c`, and 30G stays the default. The shell still does not set `SCCACHE_DIR`.
- CI is unchanged. `setup-nix-dev-shell` sources `nix print-dev-env` output through `BASH_ENV`. That output ends with `eval "${shellHook:-}"`, so every bash step still gets 30G. No CI job sets the variable before entering the default shell, and `RUSTC_WRAPPER` and `CARGO_INCREMENTAL` are untouched.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
