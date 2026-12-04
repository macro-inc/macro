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
source: backfilled
---

# fix(xtask): run_local leaves Macro computers off unless --computers docker

[#11370](https://github.com/macro-inc/macro/pull/11370), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Since Macro computers landed, `just run_local` defaulted to the Docker
computer fleet. Every start built two Nix images first,
`.#macro-box-docker` and `.#macro-box-agent-docker`, and each one built
macrod and harnessd from almost the whole repository with no dependency
cache. Any change, a web-only one included, rebuilt both from scratch in
release mode: about 9 and 5.5 minutes on one machine today, before the
stack started.

## Fix

- `run_local`, `stack up`, `gen-compose` and `validate-local-compose`
  default to computers off: no image builds and no `COMPUTERS_*` env.
  `--computers docker` turns them on, and a local stack started without it
  prints how. `ComputersArgs::fleet()` loses its per-command default.
- The macro-box images take macrod and harnessd from new packages,
  `.#macro-box-macrod` and `.#macro-box-harnessd` (`nix/cloud-storage.nix`).
  These build the way the deploy leaves already do: a pruned source from
  `.github/workspace-dep-closures.json` over third-party deps built once
  per `Cargo.lock`. The desktop app's sidecar keeps `.#macrod`. Nothing
  else used tauri-desktop's `.#harnessd`, so it is removed.
- `docs/development/running-locally.md` and `nix/macro-box/AGENTS.md`
  describe the new default and the packages. A stack resumed without
  `--computers docker` keeps any computer containers it ran before but
  drives none of them; `--fresh` removes them.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
