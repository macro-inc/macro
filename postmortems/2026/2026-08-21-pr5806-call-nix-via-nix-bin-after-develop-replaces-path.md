---
pr: 5806
title: "fix(cloud): call nix via NIX_BIN after develop replaces PATH"
date: 2026-08-21
area: "cloud"
crates: []
paths:
  - ".cursor/cloud-lib.sh"
severity: user-facing
source: enriched
---

# fix(cloud): call nix via NIX_BIN after develop replaces PATH

[#5806](https://github.com/macro-inc/macro/pull/5806), merged 2026-08-21.

## Symptom

A Cursor environment bake failed with `nix` unavailable during the local stack binary build.

## Root cause

`install.sh` reentered the flake with `nix develop --command`, replacing `PATH`. `build_local_stack_binaries` still called bare `nix`.

## Fix

`.cursor/cloud-lib.sh` invokes the configured `NIX_BIN` for the local stack build. This uses the same binary path as the other helpers.

## How it was found

The first post-merge bake log showed the command failing at the local stack build.

## Prevention

No new regression test added.

## Prior art

None found.
