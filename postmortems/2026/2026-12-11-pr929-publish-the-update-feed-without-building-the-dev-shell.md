---
pr: 929
title: "fix(desktop-release): publish the update feed without building the dev shell"
date: 2026-12-11
area: "desktop-release"
crates:
  - "xtask_workflows"
paths:
  - ".github/workflows/build_desktop_on_tag.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/publish_desktop_updates.sh"
severity: user-facing
source: written
---

# fix(desktop-release): publish the update feed without building the dev shell

[#929](https://github.com/macro-inc/macro-internal/pull/929).

## Symptom

Desktop releases v2026.12.10.0 and v2026.12.10.2 failed their macOS builds, and
`Sign and publish desktop updates` then failed too, so Linux (and Windows) apps
got no update although their builds and installers succeeded.

## Root cause

`publish_desktop_updates.sh` ran `desktop-release.mjs` through `nix develop`,
which builds the whole dev shell (rustc for many targets) on the hosted
ubuntu runner. It ran out of disk before writing the feed.

## Fix

Run the script with `nix shell --inputs-from . nixpkgs#bun`: it imports only
Node builtins. The signing step already used `nix shell` for its tools.

## How it was found

The failed runs' logs: "No space left on device" while `nix develop` built
rustc in the feed step.

## Prevention

A test asserts no feed script runs `nix develop`, and a test covers a new
version promoted with only Linux and Windows.

## Prior art

- #13402 publish each platform independently: made the feed job run when any platform published; this run reached it and failed later.
- #700 build mj on macOS so the dev shell works: the macOS failure in the same runs, a dev-shell build break.
