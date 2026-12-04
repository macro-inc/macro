---
pr: 5866
title: "fix(ci): publish local-stack-binaries on every main push"
date: 2026-08-24
area: "ci"
crates: []
paths:
  - ".github/workflows/push_local_stack_binaries.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/push_local_stack_binaries.rs"
severity: ci
source: backfilled
---

# fix(ci): publish local-stack-binaries on every main push

[#5866](https://github.com/macro-inc/macro/pull/5866), merged 2026-08-24.

## Symptom

`push_local_stack_binaries.yml` gated on a `paths` filter (`Cargo.*`, `crates/**`, `services/**`, `nix/**`, `flake.*`). The stack derivation hashes depend on more than that: Rust anywhere in the workspace including `tooling/` (via `filterCargoSources` → `mkDummySrc`), root `*.md` (via `rootDepsSrc`, copied into every pruned service source), and `.sh`/`.sql`/`.json` assets. A paths list cannot faithfully enumerate the Nix src filters.

On 2026-08-23 the evening merges (#5863 + #5853 — `tooling/**` xtask Rust, root `CLAUDE.md`/`README.md`, `.cursor/*.sh`) changed **every** stack binary hash without matching the filter. Nothing published to `s3://macro-nix-cache`, so:

- the 22:30 UTC environment bake compiled all 16 binaries from source (~1h, then failed on an unrelated `macro-agent-harness` docker-build nix-store race),
- the 23:41 UTC bake is compiling the identical derivations again,
- both running Cloud agents that merged main compiled them again on their own VMs (~1h49m observed).

Four full from-source compiles of the same derivation set in one evening. Verified against build logs `bld-20260823-464098b7` / `bld-20260823-f7cbb08f` (S3 substitution itself worked — 1,871 and 1,215 `copying path` lines; only the top-level hashes were absent) and the workflow run history (last publish: `40c815713` at 03:57 UTC; no runs for the evening merges).

## Root cause

_not recorded_

## Fix

Run on every push to `main`, no paths filter. When hashes are unchanged the `nix build` fully substitutes and the run completes in under a minute (the run for `91a7c07f` took 46 seconds), so the always-run cost is near-free — and it can never drift out of sync with the src filters again.

## How it was found

_not recorded_

## Prevention

- [x] `cargo x workflows` regenerated cleanly; only `push_local_stack_binaries.yml` changed (paths filter removed, nothing else)
- [x] `cargo test -p xtask_workflows` — 10 passed (includes the embedded-path-filter validation)
- [x] `cargo fmt`

After merge, this push itself triggers the workflow and backfills the current main hashes. Until then, `workflow_dispatch` on main can backfill manually.


<div><a href="https://cursor.com/agents/bc-465178fd-253b-4885-b3a1-91518a3aebad?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-465178fd-253b-4885-b3a1-91518a3aebad&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
