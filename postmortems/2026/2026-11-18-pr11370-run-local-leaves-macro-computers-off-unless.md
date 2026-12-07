---
pr: 11370
title: "fix(xtask): run_local leaves Macro computers off unless --computers docker"
date: 2026-11-18
area: "xtask"
crates: []
paths:
  - "docs/development/running-locally.md"
  - "nix/cloud-storage.nix"
  - "nix/macro-box/AGENTS.md"
  - "nix/macro-box/macro-box.nix"
  - "nix/tauri-desktop.nix"
  - "tooling/xtask/crates/xtask_local/src/local.rs"
  - "tooling/xtask/crates/xtask_local/src/local/cli.rs"
  - "tooling/xtask/crates/xtask_local/src/local/cli/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/computers.rs"
  - "tooling/xtask/crates/xtask_local/src/local/computers/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/stack.rs"
  - "tooling/xtask/crates/xtask_local/src/local/supervisor.rs"
severity: user-facing
source: enriched
---

# fix(xtask): run_local leaves Macro computers off unless --computers docker

[#11370](https://github.com/macro-inc/macro/pull/11370), merged 2026-11-18.

## Symptom

Starting the local stack could rebuild two computer fleet images after an unrelated web change, delaying startup by minutes.

## Root cause

Local commands defaulted to the Docker computer fleet. The two guest images built their daemons from a broad source tree without reusable dependency artifacts.

## Fix

Local stack generation makes the computers fleet opt-in with `--computers docker`. `nix/cloud-storage.nix` builds the fleet daemons from pruned sources with reusable third-party dependencies.

## How it was found

The PR records image builds taking about nine and five and a half minutes before stack startup.

## Prevention

`tooling/xtask/crates/xtask_local/src/local/cli/test.rs` and `local/computers/test.rs` cover fleet selection and local command defaults.

## Prior art

None found.
